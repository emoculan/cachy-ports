#!/usr/bin/env python3
"""Host tests for the QML bridge: StdioCollector and CachyProcess."""
import json
import os
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import qt_harness  # noqa: E402
from cachy_port_doctor.bridge import CachyProcess, StdioCollector  # noqa: E402

PYTHON = "/usr/bin/python3"


def _safe_delete(obj):
    try:
        obj.deleteLater()
    except RuntimeError:
        pass
    qt_harness.process_events()


class StdioCollectorTests(unittest.TestCase):
    def setUp(self):
        qt_harness.ensure_app()

    def make_collector(self):
        collector = StdioCollector()
        self.addCleanup(_safe_delete, collector)
        return collector

    def test_initial_state(self):
        collector = self.make_collector()
        self.assertEqual(collector.text, "")
        self.assertTrue(collector.waitForEnd)
        self.assertEqual(collector.property("text"), "")
        self.assertEqual(collector.property("waitForEnd"), True)

    def test_append_accumulates_and_ignores_empty_chunks(self):
        collector = self.make_collector()
        events = []
        collector.dataChanged.connect(lambda: events.append("data"))
        collector.textChanged.connect(lambda: events.append("text"))
        collector.append("hello")
        self.assertEqual(collector.text, "hello")
        collector.append("")
        self.assertEqual(collector.text, "hello")
        collector.append(" world\n")
        self.assertEqual(collector.text, "hello world\n")
        self.assertEqual(events, ["data", "text", "data", "text"])

    def test_clear_emits_only_when_text_present(self):
        collector = self.make_collector()
        events = []
        collector.dataChanged.connect(lambda: events.append("data"))
        collector.textChanged.connect(lambda: events.append("text"))
        collector.clear()
        self.assertEqual(events, [])
        collector.append("abc")
        events.clear()
        collector.clear()
        self.assertEqual(collector.text, "")
        self.assertEqual(events, ["data", "text"])
        collector.clear()
        self.assertEqual(events, ["data", "text"])

    def test_finish_emits_stream_finished_and_preserves_text(self):
        collector = self.make_collector()
        finished = []
        collector.streamFinished.connect(lambda: finished.append(collector.text))
        collector.append("tail")
        collector.finish()
        self.assertEqual(collector.text, "tail")
        self.assertEqual(finished, ["tail"])

    def test_wait_for_end_setter_coerces_and_emits_only_on_change(self):
        collector = self.make_collector()
        events = []
        collector.waitForEndChanged.connect(lambda: events.append(collector.waitForEnd))
        collector.waitForEnd = False
        collector.waitForEnd = False
        collector.waitForEnd = 0
        self.assertEqual(events, [False])
        self.assertFalse(collector.waitForEnd)
        collector.waitForEnd = True
        collector.waitForEnd = 1
        collector.waitForEnd = "yes"
        self.assertEqual(events, [False, True])
        self.assertTrue(collector.waitForEnd)

    def test_append_enforces_hard_output_cap(self):
        from cachy_port_doctor.bridge import MAX_OUTPUT_CHARS
        collector = self.make_collector()
        chunk = "x" * (1024 * 1024)
        for _ in range(5):
            collector.append(chunk)
        self.assertTrue(collector.truncated)
        self.assertEqual(len(collector.text), MAX_OUTPUT_CHARS)
        collector.clear()
        self.assertFalse(collector.truncated)
        self.assertEqual(collector.text, "")


class _ProcessTestCase(unittest.TestCase):
    def setUp(self):
        qt_harness.ensure_app()

    def new_process(self, stdout=True, stderr=True):
        proc = CachyProcess()
        out = StdioCollector() if stdout else None
        err = StdioCollector() if stderr else None
        if out is not None:
            proc.stdout = out
        if err is not None:
            proc.stderr = err
        for collector in (out, err):
            if collector is not None:
                self.addCleanup(_safe_delete, collector)
        self.addCleanup(self._dispose_process, proc)
        return proc, out, err

    @staticmethod
    def _dispose_process(proc):
        try:
            active = proc._proc
            if active is not None:
                active.kill()
                active.waitForFinished(1000)
        except RuntimeError:
            pass
        try:
            proc.deleteLater()
        except RuntimeError:
            pass
        qt_harness.process_events()

    def run_process(self, proc, exited, timeout_ms=3000):
        proc.running = True
        ok = qt_harness.wait_until(
            lambda: bool(exited) and not proc.running, timeout_ms=timeout_ms
        )
        self.assertTrue(
            ok,
            f"process did not finish in {timeout_ms}ms; running={proc.running}, exited={exited}",
        )


class CachyProcessPropertyTests(_ProcessTestCase):
    def test_defaults_and_qml_property_access(self):
        proc, out, err = self.new_process(stdout=False, stderr=False)
        self.assertFalse(proc.running)
        self.assertEqual(proc.command, [])
        self.assertIsNone(proc.stdout)
        self.assertIsNone(proc.stderr)
        self.assertFalse(proc.clearEnvironment)
        self.assertEqual(proc.environment, {})
        self.assertEqual(proc.property("running"), False)
        self.assertEqual(proc.property("command"), [])
        self.assertEqual(proc.property("clearEnvironment"), False)
        self.assertEqual(proc.property("environment"), {})

    def test_command_setter_coerces_emits_and_returns_copy(self):
        proc, _, _ = self.new_process(stdout=False, stderr=False)
        events = []
        proc.commandChanged.connect(lambda: events.append(proc.command))
        proc.command = ["/bin/echo", 42]
        self.assertEqual(proc.command, ["/bin/echo", "42"])
        self.assertEqual(events, [["/bin/echo", "42"]])
        proc.command = ["/bin/echo", "42"]
        self.assertEqual(len(events), 1)
        proc.command = "solo"
        self.assertEqual(proc.command, ["solo"])
        proc.command = None
        self.assertEqual(proc.command, [])
        proc.command = ("a", "b")
        self.assertEqual(proc.command, ["a", "b"])
        self.assertEqual(len(events), 4)
        returned = proc.command
        returned.append("mutated")
        self.assertEqual(proc.command, ["a", "b"])

    def test_stdout_and_stderr_setters_emit_only_on_change(self):
        proc, _, _ = self.new_process(stdout=False, stderr=False)
        out = StdioCollector()
        err = StdioCollector()
        self.addCleanup(_safe_delete, out)
        self.addCleanup(_safe_delete, err)
        out_events = []
        err_events = []
        proc.stdoutChanged.connect(lambda: out_events.append(proc.stdout))
        proc.stderrChanged.connect(lambda: err_events.append(proc.stderr))

        proc.stdout = out
        proc.stdout = out
        self.assertIs(proc.stdout, out)
        self.assertEqual(out_events, [out])
        proc.stdout = None
        self.assertIsNone(proc.stdout)
        self.assertEqual(out_events, [out, None])

        proc.stderr = err
        proc.stderr = err
        self.assertIs(proc.stderr, err)
        self.assertEqual(err_events, [err])
        proc.stderr = None
        self.assertIsNone(proc.stderr)
        self.assertEqual(err_events, [err, None])

    def test_environment_and_clear_environment(self):
        proc, _, _ = self.new_process(stdout=False, stderr=False)
        clear_events = []
        env_events = []
        proc.clearEnvironmentChanged.connect(
            lambda: clear_events.append(proc.clearEnvironment)
        )
        proc.environmentChanged.connect(lambda: env_events.append(proc.environment))

        proc.clearEnvironment = True
        proc.clearEnvironment = 1
        proc.clearEnvironment = False
        proc.clearEnvironment = 0
        self.assertEqual(clear_events, [True, False])
        self.assertFalse(proc.clearEnvironment)

        proc.environment = {"PATH": "/usr/bin", "COUNT": 5}
        self.assertEqual(proc.environment, {"PATH": "/usr/bin", "COUNT": "5"})
        self.assertEqual(len(env_events), 1)
        proc.environment = {"PATH": "/usr/bin", "COUNT": 5}
        self.assertEqual(len(env_events), 1)
        returned = proc.environment
        returned["COUNT"] = "mutated"
        self.assertEqual(proc.environment["COUNT"], "5")
        proc.environment = None
        self.assertEqual(proc.environment, {})
        self.assertEqual(len(env_events), 2)
        proc.environment = {"A": "1"}
        self.assertEqual(len(env_events), 3)

    def test_empty_command_does_not_leave_running_true(self):
        proc, out, err = self.new_process()
        running_events = []
        exited = []
        proc.runningChanged.connect(lambda: running_events.append(proc.running))
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        proc.running = True
        qt_harness.wait_until(lambda: False, timeout_ms=40)
        self.assertFalse(proc.running)
        self.assertEqual(running_events, [])
        self.assertEqual(exited, [])
        proc.running = False
        proc.signal(9)
        self.assertFalse(proc.running)
        self.assertEqual(out.text, "")
        self.assertEqual(err.text, "")


class CachyProcessSubprocessTests(_ProcessTestCase):
    def test_command_argv_runs_and_collectors_receive_text(self):
        proc, out, err = self.new_process()
        running_events = []
        exited = []
        stdout_finished = []
        stderr_finished = []
        proc.runningChanged.connect(lambda: running_events.append(proc.running))
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        out.streamFinished.connect(lambda: stdout_finished.append(out.text))
        err.streamFinished.connect(lambda: stderr_finished.append(err.text))
        script = (
            "import sys; "
            "sys.stdout.write('out:' + '|'.join(sys.argv[1:])); "
            "sys.stderr.write('err-text')"
        )
        proc.command = [PYTHON, "-I", "-B", "-c", script, "alpha", "beta gamma"]
        self.run_process(proc, exited)
        self.assertEqual(out.text, "out:alpha|beta gamma")
        self.assertEqual(err.text, "err-text")
        self.assertEqual(stdout_finished, ["out:alpha|beta gamma"])
        self.assertEqual(stderr_finished, ["err-text"])
        self.assertEqual(exited, [(0, 0)])
        self.assertEqual(running_events, [True, False])
        self.assertFalse(proc.running)

    def test_event_order_streams_before_exited_before_running_false(self):
        proc, out, err = self.new_process()
        events = []
        proc.runningChanged.connect(lambda: events.append(("running", proc.running)))
        proc.exited.connect(lambda code, status: events.append(("exited", code, status)))
        out.dataChanged.connect(lambda: events.append(("data", out.text)))
        out.streamFinished.connect(lambda: events.append(("stream", out.text)))
        err.streamFinished.connect(lambda: events.append(("err-stream", err.text)))
        proc.command = [
            PYTHON, "-I", "-B", "-c",
            "import sys; sys.stdout.write('hello'); sys.stderr.write('oops')",
        ]
        exited = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        self.run_process(proc, exited)

        self.assertEqual(events[0], ("running", True))
        self.assertEqual(events[-2], ("exited", 0, 0))
        self.assertEqual(events[-1], ("running", False))
        names = [event[0] for event in events]
        self.assertIn("data", names)
        data_indices = [i for i, name in enumerate(names) if name == "data"]
        stream_index = names.index("stream")
        err_stream_index = names.index("err-stream")
        exited_index = len(names) - 2
        self.assertTrue(all(index < stream_index for index in data_indices))
        self.assertLess(stream_index, exited_index)
        self.assertLess(err_stream_index, exited_index)
        self.assertEqual(out.text, "hello")
        self.assertEqual(err.text, "oops")

    def test_nonzero_exit_code_is_reported_with_normal_status(self):
        proc, _, _ = self.new_process(stdout=False, stderr=False)
        exited = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        proc.command = [PYTHON, "-I", "-B", "-c", "import sys; sys.exit(7)"]
        self.run_process(proc, exited)
        self.assertEqual(exited, [(7, 0)])
        self.assertFalse(proc.running)

    def test_signal_9_kills_sleeping_child_promptly(self):
        proc, out, _ = self.new_process()
        exited = []
        running_events = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        proc.runningChanged.connect(lambda: running_events.append(proc.running))
        proc.command = [
            PYTHON, "-I", "-B", "-c",
            "import sys, time; sys.stdout.write('started'); "
            "sys.stdout.flush(); time.sleep(30)",
        ]
        proc.running = True
        self.assertTrue(
            qt_harness.wait_until(lambda: "started" in out.text, timeout_ms=3000),
            f"child did not start; stdout={out.text!r}",
        )
        started_at = time.monotonic()
        proc.signal(9)
        self.assertTrue(
            qt_harness.wait_until(lambda: bool(exited) and not proc.running,
                                  timeout_ms=2000),
            f"child survived SIGKILL; exited={exited}, running={proc.running}",
        )
        elapsed = time.monotonic() - started_at
        self.assertLess(elapsed, 2.0)
        self.assertEqual(exited, [(9, 1)])
        self.assertEqual(running_events, [True, False])
        self.assertFalse(proc.running)

    def test_running_false_kills_child_and_reports_crash_exit(self):
        proc, out, _ = self.new_process()
        exited = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        proc.command = [
            PYTHON, "-I", "-B", "-c",
            "import sys, time; sys.stdout.write('ready'); "
            "sys.stdout.flush(); time.sleep(30)",
        ]
        proc.running = True
        self.assertTrue(
            qt_harness.wait_until(lambda: "ready" in out.text, timeout_ms=3000),
            f"child did not start; stdout={out.text!r}",
        )
        proc.running = False
        self.assertTrue(
            qt_harness.wait_until(lambda: bool(exited) and not proc.running,
                                  timeout_ms=2000),
            f"child survived running=false; exited={exited}, running={proc.running}",
        )
        self.assertEqual(exited, [(9, 1)])
        self.assertFalse(proc.running)

    def test_clear_environment_passes_only_environment_map(self):
        proc, out, err = self.new_process()
        env_map = {
            "PATH": "/usr/bin:/bin",
            "LC_ALL": "C",
            "CACHY_TEST_EXTRA": "hello",
        }
        proc.clearEnvironment = True
        proc.environment = env_map
        proc.command = [
            PYTHON, "-I", "-B", "-c",
            "import json, os; print(json.dumps(dict(os.environ), sort_keys=True))",
        ]
        exited = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        self.run_process(proc, exited)
        self.assertEqual(json.loads(out.text), env_map)
        self.assertEqual(err.text, "")
        self.assertEqual(exited, [(0, 0)])

    def test_inherited_environment_allows_overrides(self):
        proc, out, _ = self.new_process()
        proc.clearEnvironment = False
        script = "import json, os; print(json.dumps(dict(os.environ), sort_keys=True))"
        with mock.patch.dict(
            os.environ,
            {"CACHY_BRIDGE_INHERITED_ONLY": "from-parent"},
        ):
            proc.environment = {"CACHY_BRIDGE_OVERRIDE": "from-map"}
            proc.command = [PYTHON, "-I", "-B", "-c", script]
            exited = []
            proc.exited.connect(lambda code, status: exited.append((code, status)))
            self.run_process(proc, exited)
        child_env = json.loads(out.text)
        self.assertEqual(child_env["CACHY_BRIDGE_INHERITED_ONLY"], "from-parent")
        self.assertEqual(child_env["CACHY_BRIDGE_OVERRIDE"], "from-map")
        self.assertIn("PATH", child_env)

    def test_failed_start_reports_exit_and_not_running(self):
        proc, _, _ = self.new_process()
        exited = []
        running_events = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        proc.runningChanged.connect(lambda: running_events.append(proc.running))
        proc.command = ["/nonexistent/cachy-port-doctor-missing-binary"]
        self.run_process(proc, exited, timeout_ms=2000)
        self.assertEqual(exited, [(-1, 1)])
        self.assertEqual(running_events, [True, False])
        self.assertFalse(proc.running)

    def test_restart_clears_collectors_before_second_run(self):
        proc, out, err = self.new_process()
        exited = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        proc.command = [PYTHON, "-I", "-B", "-c", "print('run-one')"]
        self.run_process(proc, exited)
        self.assertEqual(out.text.strip(), "run-one")
        self.assertEqual(len(exited), 1)

        proc.command = [PYTHON, "-I", "-B", "-c", "print('run-two')"]
        self.run_process(proc, exited)
        self.assertEqual(out.text.strip(), "run-two")
        self.assertEqual(err.text, "")
        self.assertEqual(exited, [(0, 0), (0, 0)])

    def test_start_replaces_existing_running_qprocess_without_attribute_error(self):
        proc, out, _ = self.new_process()
        exited = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        proc.command = [
            PYTHON, "-I", "-B", "-c",
            "import sys, time; sys.stdout.write('first'); sys.stdout.flush(); time.sleep(30)",
        ]
        proc.running = True
        self.assertTrue(
            qt_harness.wait_until(lambda: "first" in out.text, timeout_ms=3000),
            f"first child did not start; stdout={out.text!r}",
        )
        # Re-enter _start() while self._proc is active; must call waitForFinished, not wait.
        proc.command = [PYTHON, "-I", "-B", "-c", "print('second')"]
        proc._start()
        self.assertTrue(
            qt_harness.wait_until(lambda: len(exited) >= 2 and not proc.running, timeout_ms=3000),
            f"replacement process did not finish; running={proc.running}, exited={exited}",
        )
        self.assertEqual(out.text.strip(), "second")
        self.assertEqual(exited, [(9, 1), (0, 0)])

    def test_split_multibyte_utf8_across_pipe_chunks_is_preserved(self):
        proc, out, _ = self.new_process()
        exited = []
        proc.exited.connect(lambda code, status: exited.append((code, status)))
        # Emit a 3-byte UTF-8 ellipsis ('…' = e2 80 a6) and Turkish letters split mid-sequence.
        script = (
            "import os, time; "
            "b = 'cachy…şğü'.encode('utf-8'); "
            "os.write(1, b[:6]); time.sleep(0.05); "
            "os.write(1, b[6:8]); time.sleep(0.05); "
            "os.write(1, b[8:])"
        )
        proc.command = [PYTHON, "-I", "-B", "-c", script]
        self.run_process(proc, exited)
        self.assertEqual(out.text, "cachy…şğü")
        self.assertNotIn("\ufffd", out.text)


if __name__ == "__main__":
    unittest.main()
