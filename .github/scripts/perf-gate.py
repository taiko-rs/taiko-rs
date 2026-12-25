#!/usr/bin/env python3
"""Compares `perf_audit` runs of a pull request's base and head (docs/performance-audit.md).

Supports two modes:

1. Callgrind mode (`--callgrind-base <dir> --callgrind-head <dir>`):
   Reads Valgrind Callgrind dumps (`callgrind.out.*`) produced by client requests
   `desc: Trigger: Client Request: <name> batch=<N>` and compares deterministic instruction counts
   (`Ir` per call), reporting estimated cycles (`Est. Cycles`) alongside them. Fails when head
   uses more than THRESHOLD (default 5%) and FLOOR_IR (default 500) more instructions per call.
   Optional `--base` / `--head` stdout logs are also scanned for deterministic `AUDIT <name>: <n>`
   counts (such as shapes drawn).

2. Wall-clock mode (`--base <log...> --head <log...>` without `--callgrind-*`):
   Compares `AUDIT <name>: p50_us=<x> p95_us=<y>` timings across repeated runs using the lowest
   p50 per case (for local ad-hoc runs without Valgrind).

Exits 1 on a failure unless WAIVED=true (the pull request's `perf-regression-ok` label).
"""

import argparse
import glob
import os
import re
import statistics
import sys

TIMING = re.compile(r'AUDIT (\S+): p50_us=([0-9.]+) p95_us=([0-9.]+)')
COUNT = re.compile(r'AUDIT (\S+): ([0-9]+)\s*$')
CG_TRIGGER = re.compile(r'^desc:\s*Trigger:\s*Client Request:\s*(\S+)(?:\s+batch=(\d+))?\s*$')

# Wall-clock only: timings of other threads, locks and the file system are too noisy on shared
# runners to gate on.
NOISY = ('skin/async/worker-completion', 'mutex/', 'hash/first/', 'game/prepare/',
         'select/title-sort/50000', 'select/refilter/50000', 'select/search/50000')


def load_logs(paths):
    timings, counts = {}, {}
    for path in paths:
        with open(path, encoding='utf8', errors='replace') as f:
            for line in f:
                m = TIMING.search(line)
                if m:
                    timings.setdefault(m[1], []).append((float(m[2]), float(m[3])))
                    continue
                m = COUNT.search(line)
                if m:
                    counts.setdefault(m[1], set()).add(int(m[2]))
    return timings, counts


def parse_callgrind_file(path):
    """Return `(name, ir_per_call, est_cycles_per_call)` or `None` for non-client-request dumps."""
    name = None
    batch = 1
    events = None
    summary = None
    totals = None
    with open(path, encoding='utf8', errors='replace') as f:
        for line in f:
            if name is None and line.startswith('desc:'):
                m = CG_TRIGGER.match(line)
                if m:
                    name = m[1]
                    if m[2]:
                        batch = max(1, int(m[2]))
            elif events is None and line.startswith('events:'):
                events = line.split(':', 1)[1].split()
            elif line.startswith('summary:'):
                summary = [int(x) for x in line.split(':', 1)[1].split()]
            elif line.startswith('totals:'):
                totals = [int(x) for x in line.split(':', 1)[1].split()]
    if name is None or events is None:
        return None
    values = summary if summary is not None else totals
    if not values:
        return None
    counts = dict(zip(events, values))
    ir = counts.get('Ir')
    if ir is None:
        return None
    ir_per_call = ir / batch
    est = None
    if all(k in counts for k in ('I1mr', 'D1mr', 'D1mw', 'ILmr', 'DLmr', 'DLmw')):
        l1 = counts['I1mr'] + counts['D1mr'] + counts['D1mw']
        ll = counts['ILmr'] + counts['DLmr'] + counts['DLmw']
        est = (ir + 10 * l1 + 100 * ll) / batch
    return name, ir_per_call, est


def load_callgrind_dir(directory):
    """Load all client-request Callgrind dumps from `directory`."""
    cases = {}
    pattern = os.path.join(directory, 'callgrind.out.*')
    for path in sorted(glob.glob(pattern)):
        parsed = parse_callgrind_file(path)
        if parsed is None:
            continue
        name, ir, est = parsed
        cases[name] = (ir, est)
    return cases


def best(runs):
    return min(r[0] for r in runs)


def median(runs, i):
    return statistics.median(r[i] for r in runs)


def fmt_us(us):
    return f'{us:,.1f}' if us >= 10 else f'{us:.3f}'


def fmt_ir(val):
    if val >= 100:
        return f'{val:,.0f}'
    return f'{val:,.1f}'


def fmt_cg_cell(ir, est):
    if est is None:
        return fmt_ir(ir)
    return f'{fmt_ir(ir)} (est {fmt_ir(est)})'


def compare_callgrind(args):
    base = load_callgrind_dir(args.callgrind_base)
    head = load_callgrind_dir(args.callgrind_head)
    _, base_counts = load_logs(args.base or [])
    _, head_counts = load_logs(args.head or [])

    if not head:
        text = '## Perf gate (Callgrind)\n\n**Error:** no Callgrind measurements found in head.\n'
        emit(text)
        return 1

    # Guard against Callgrind counter underflow (u64::MAX) or zero-count instrumentation bugs.
    invalid = [
        f'`{n}` (Ir={ir:,.0f})'
        for n, (ir, _) in sorted(head.items())
        if ir <= 0 or ir >= 10**15
    ]
    if invalid:
        text = (
            '## Perf gate (Callgrind)\n\n'
            '**Error:** invalid Callgrind Ir counts in head: '
            + ', '.join(invalid)
            + '\n'
        )
        emit(text)
        return 1

    threshold = args.threshold if args.threshold is not None else float(os.environ.get('THRESHOLD', '0.05'))
    floor_ir = args.floor_ir
    rows, failures, notes = [], [], []
    for name in sorted(set(base) | set(head)):
        if name not in base:
            rows.append((name, '', fmt_cg_cell(*head[name]), '', 'new'))
            continue
        if name not in head:
            rows.append((name, fmt_cg_cell(*base[name]), '', '', 'gone'))
            continue
        b_ir, b_est = base[name]
        h_ir, h_est = head[name]
        change = (h_ir - b_ir) / b_ir if b_ir > 0 else 0.0
        verdict = ''
        if change > threshold and h_ir - b_ir > floor_ir:
            verdict = '**SLOWER**'
            failures.append(name)
        elif change < -threshold and b_ir - h_ir > floor_ir:
            verdict = 'faster'
        rows.append((
            name,
            fmt_cg_cell(b_ir, b_est),
            fmt_cg_cell(h_ir, h_est),
            f'{change:+.2%}',
            verdict,
        ))
    for name in sorted(set(base_counts) & set(head_counts)):
        if base_counts[name] != head_counts[name]:
            notes.append(f'- `{name}`: {sorted(base_counts[name])} -> {sorted(head_counts[name])}')

    out = [
        '## Perf gate (Callgrind)',
        '',
        f'Instruction counts (`Ir`) per call from Valgrind Callgrind (estimated cycles in parentheses). '
        f'Fails at more than {threshold:.0%} and {floor_ir:g} Ir slower.',
        '',
        '| case | base Ir | head Ir | change | |',
        '|---|---:|---:|---:|---|',
    ]
    out += [f'| `{n}` | {b} | {h} | {c} | {v} |' for n, b, h, c, v in rows]
    if notes:
        out += ['', 'Counts that changed (shapes drawn and the like):', ''] + notes
    waived = os.environ.get('WAIVED', '').lower() == 'true'
    if not base:
        out += ['', f'Base has no Callgrind measurements yet (transition run); verified {len(head)} head case(s).']
    elif failures:
        out += ['', f'**{len(failures)} case(s) slower:** ' + ', '.join(f'`{f}`' for f in failures)]
        if waived:
            out += ['', 'Waived by the `perf-regression-ok` label.']
    text = '\n'.join(out) + '\n'
    emit(text)
    return 1 if failures and not waived else 0


def compare_wallclock(args):
    base, base_counts = load_logs(args.base)
    head, head_counts = load_logs(args.head)
    threshold = args.threshold if args.threshold is not None else float(os.environ.get('THRESHOLD', '0.10'))
    rows, failures, notes = [], [], []
    for name in sorted(set(base) | set(head)):
        if name not in base:
            rows.append((name, '', fmt_us(best(head[name])), '', 'new'))
            continue
        if name not in head:
            rows.append((name, fmt_us(best(base[name])), '', '', 'gone'))
            continue
        b, h = best(base[name]), best(head[name])
        change = (h - b) / b if b > 0 else 0.0
        verdict = ''
        if change > threshold and h - b > args.floor_us:
            if name.startswith(NOISY):
                verdict = 'slower (noisy, not gated)'
            else:
                verdict = '**SLOWER**'
                failures.append(name)
        elif change < -threshold and b - h > args.floor_us:
            verdict = 'faster'
        rows.append((
            name,
            f'{fmt_us(b)} (p95 {fmt_us(median(base[name], 1))})',
            f'{fmt_us(h)} (p95 {fmt_us(median(head[name], 1))})',
            f'{change:+.1%}',
            verdict,
        ))
    for name in sorted(set(base_counts) & set(head_counts)):
        if base_counts[name] != head_counts[name]:
            notes.append(f'- `{name}`: {sorted(base_counts[name])} -> {sorted(head_counts[name])}')

    out = [
        '## Perf gate',
        '',
        f'Lowest p50 of {len(args.base)} base and {len(args.head)} head runs (p95: median), '
        f'in microseconds. '
        f'Fails at more than {threshold:.0%} and {args.floor_us:g} us slower.',
        '',
        '| case | base | head | change | |',
        '|---|---:|---:|---:|---|',
    ]
    out += [f'| `{n}` | {b} | {h} | {c} | {v} |' for n, b, h, c, v in rows]
    if notes:
        out += ['', 'Counts that changed (shapes drawn and the like):', ''] + notes
    waived = os.environ.get('WAIVED', '').lower() == 'true'
    if failures:
        out += ['', f'**{len(failures)} case(s) slower:** ' + ', '.join(f'`{f}`' for f in failures)]
        if waived:
            out += ['', 'Waived by the `perf-regression-ok` label.']
    elif not rows:
        out += ['', 'No cases in common (the base has no perf audit yet).']
    text = '\n'.join(out) + '\n'
    emit(text)
    return 1 if failures and not waived else 0


def emit(text):
    print(text)
    summary = os.environ.get('GITHUB_STEP_SUMMARY')
    if summary:
        with open(summary, 'a', encoding='utf8') as f:
            f.write(text)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--callgrind-base', help='Directory with base callgrind.out.* dumps')
    ap.add_argument('--callgrind-head', help='Directory with head callgrind.out.* dumps')
    ap.add_argument('--base', nargs='+', help='Base stdout log(s)')
    ap.add_argument('--head', nargs='+', help='Head stdout log(s)')
    ap.add_argument('--threshold', type=float, default=None)
    ap.add_argument('--floor-ir', type=float, default=float(os.environ.get('FLOOR_IR', '500')))
    ap.add_argument('--floor-us', type=float, default=float(os.environ.get('FLOOR_US', '2')))
    args = ap.parse_args()

    if args.callgrind_base or args.callgrind_head:
        if not (args.callgrind_base and args.callgrind_head):
            ap.error('--callgrind-base and --callgrind-head must be provided together')
        return compare_callgrind(args)
    if not (args.base and args.head):
        ap.error('--base and --head are required in wall-clock mode')
    return compare_wallclock(args)


if __name__ == '__main__':
    sys.exit(main())
