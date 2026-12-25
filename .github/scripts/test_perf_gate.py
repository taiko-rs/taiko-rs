#!/usr/bin/env python3
"""Unit tests for .github/scripts/perf-gate.py."""

import os
import subprocess
import sys
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'perf-gate.py')


def write_cg(directory, filename, trigger, ir, l1=(0, 0, 0), ll=(0, 0, 0), use_totals=False):
    key = 'totals' if use_totals else 'summary'
    vals = [ir, 0, 0, l1[0], l1[1], l1[2], ll[0], ll[1], ll[2]]
    content = (
        'version: 1\n'
        'creator: callgrind-3.22.0\n'
        'pid: 1234\n'
        'cmd: taiko_rs\n'
        'part: 1\n'
        f'desc: Trigger: {trigger}\n'
        'positions: line\n'
        'events: Ir Dr Dw I1mr D1mr D1mw ILmr DLmr DLmw\n'
        f'{key}: ' + ' '.join(str(v) for v in vals) + '\n'
    )
    with open(os.path.join(directory, filename), 'w', encoding='utf8') as f:
        f.write(content)


def run_gate(args, env=None):
    full_env = os.environ.copy()
    full_env.pop('GITHUB_STEP_SUMMARY', None)
    full_env.pop('WAIVED', None)
    if env:
        full_env.update(env)
    return subprocess.run(
        [sys.executable, SCRIPT, *args],
        capture_output=True,
        text=True,
        env=full_env,
    )


class PerfGateCallgrindTests(unittest.TestCase):
    def test_passes_when_within_threshold_and_ignores_termination_dump(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = os.path.join(tmp, 'base')
            hdir = os.path.join(tmp, 'head')
            os.makedirs(bdir)
            os.makedirs(hdir)
            write_cg(bdir, 'callgrind.out.1.1', 'Client Request: draw/dense batch=10', 1_000_000, (100, 200, 50), (10, 5, 2))
            write_cg(bdir, 'callgrind.out.1', 'Program termination', 99_999_999)
            write_cg(hdir, 'callgrind.out.2.1', 'Client Request: draw/dense batch=10', 1_040_000, (100, 200, 50), (10, 5, 2), use_totals=True)
            write_cg(hdir, 'callgrind.out.2', 'Program termination', 1)

            res = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir])
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
            self.assertIn('`draw/dense`', res.stdout)
            self.assertIn('+4.00%', res.stdout)
            self.assertNotIn('**SLOWER**', res.stdout)

    def test_fails_when_slower_beyond_threshold_and_floor(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = os.path.join(tmp, 'base')
            hdir = os.path.join(tmp, 'head')
            os.makedirs(bdir)
            os.makedirs(hdir)
            write_cg(bdir, 'callgrind.out.1.1', 'Client Request: select/refilter/10000 batch=1', 500_000)
            write_cg(hdir, 'callgrind.out.2.1', 'Client Request: select/refilter/10000 batch=1', 540_000)

            res = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir])
            self.assertEqual(res.returncode, 1)
            self.assertIn('**SLOWER**', res.stdout)
            self.assertIn('`select/refilter/10000`', res.stdout)

            waived = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir], env={'WAIVED': 'true'})
            self.assertEqual(waived.returncode, 0)
            self.assertIn('Waived by the `perf-regression-ok` label.', waived.stdout)

    def test_floor_ir_suppresses_tiny_case_jitter(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = os.path.join(tmp, 'base')
            hdir = os.path.join(tmp, 'head')
            os.makedirs(bdir)
            os.makedirs(hdir)
            write_cg(bdir, 'callgrind.out.1.1', 'Client Request: game/expiry batch=100', 20_000)
            write_cg(hdir, 'callgrind.out.2.1', 'Client Request: game/expiry batch=100', 25_000)

            res = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir])
            self.assertEqual(res.returncode, 0, res.stdout)
            self.assertNotIn('**SLOWER**', res.stdout)

    def test_transition_run_when_base_has_no_callgrind_dumps(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = os.path.join(tmp, 'base')
            hdir = os.path.join(tmp, 'head')
            os.makedirs(bdir)
            os.makedirs(hdir)
            write_cg(hdir, 'callgrind.out.2.1', 'Client Request: frame/select batch=5', 500_000)

            res = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir])
            self.assertEqual(res.returncode, 0, res.stdout)
            self.assertIn('transition run', res.stdout)
            self.assertIn('`frame/select`', res.stdout)

    def test_errors_when_head_has_no_callgrind_dumps(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = os.path.join(tmp, 'base')
            hdir = os.path.join(tmp, 'head')
            os.makedirs(bdir)
            os.makedirs(hdir)

            res = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir])
            self.assertEqual(res.returncode, 1)
            self.assertIn('no Callgrind measurements found in head', res.stdout)

    def test_errors_on_zero_or_underflow_ir_counts(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = os.path.join(tmp, 'base')
            hdir = os.path.join(tmp, 'head')
            os.makedirs(bdir)
            os.makedirs(hdir)
            write_cg(hdir, 'callgrind.out.2.1', 'Client Request: bad/zero batch=1', 0)
            write_cg(hdir, 'callgrind.out.2.2', 'Client Request: bad/underflow batch=1', (1 << 64) - 1)

            res = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir])
            self.assertEqual(res.returncode, 1)
            self.assertIn('invalid Callgrind Ir counts in head', res.stdout)
            self.assertIn('`bad/zero`', res.stdout)
            self.assertIn('`bad/underflow`', res.stdout)

    def test_reports_changed_shape_counts_from_logs(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = os.path.join(tmp, 'base')
            hdir = os.path.join(tmp, 'head')
            os.makedirs(bdir)
            os.makedirs(hdir)
            write_cg(bdir, 'callgrind.out.1.1', 'Client Request: draw/dense batch=10', 100_000)
            write_cg(hdir, 'callgrind.out.2.1', 'Client Request: draw/dense batch=10', 100_000)
            blog = os.path.join(tmp, 'base.log')
            hlog = os.path.join(tmp, 'head.log')
            with open(blog, 'w', encoding='utf8') as f:
                f.write('AUDIT shapes/dense: 120\n')
            with open(hlog, 'w', encoding='utf8') as f:
                f.write('AUDIT shapes/dense: 125\n')

            res = run_gate(['--callgrind-base', bdir, '--callgrind-head', hdir, '--base', blog, '--head', hlog])
            self.assertEqual(res.returncode, 0, res.stdout)
            self.assertIn('`shapes/dense`: [120] -> [125]', res.stdout)


if __name__ == '__main__':
    unittest.main()
