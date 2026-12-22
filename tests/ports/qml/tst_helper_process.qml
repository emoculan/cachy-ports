import QtQuick
import QtTest
import org.cachy.ports.bridge 1.0
import "../../../src/ports/package/contents/ui" as Ports

// HelperProcess contract: argv quoting, env whitelist, event ordering,
// local abort on signal(9). Runs the real cachy-ports-helper wrapper with the
// Python fixtures.
TestCase {
    id: testCase
    name: "HelperProcessBridge"
    when: windowShown

    readonly property string wrapperPath: localPath("../../../target/release/cachy-ports")
    readonly property string envScript: localPath("../fixtures/ports_env.py")
    readonly property string sleepScript: localPath("../fixtures/ports_sleep.py")

    function localPath(relative) {
        return decodeURIComponent(String(Qt.resolvedUrl(relative)).replace(/^file:\/\//, ""))
    }

    Component {
        id: helperComp
        Ports.HelperProcess {}
    }

    function makeHelper(props) {
        var h = createTemporaryObject(helperComp, testCase, props || {})
        verify(h !== null)
        return h
    }

    function test_missing_command_fails_with_127() {
        var h = makeHelper({})
        var sawExited = false
        h.exited.connect(function(code, status) { sawExited = true; compare(code, 127) })
        h.running = true
        tryVerify(function() { return sawExited && !h.running }, 1500)
    }

    function test_empty_command_with_environment_still_fails_127() {
        var collector = Qt.createQmlObject(
            'import "../../../src/ports/package/contents/ui" as Ports; Ports.StdioCollector {}',
            testCase)
        var h = makeHelper({
            stdout: collector, clearEnvironment: true,
            environment: { PATH: "/usr/bin:/bin", LC_ALL: "C", LEAK: "nope" }
        })
        var codeSeen = null
        h.exited.connect(function(code, status) { codeSeen = code })
        h.running = true
        tryVerify(function() { return codeSeen !== null && !h.running }, 1500)
        compare(codeSeen, 127)
        compare(collector.text, "")
        compare(h.stderr, "empty command")
    }

    function test_argv_quoting_through_wrapper() {
        var h = makeHelper({})
        var collector = Qt.createQmlObject(
            'import "../../../src/ports/package/contents/ui" as Ports; Ports.StdioCollector {}',
            testCase)
        h.stdout = collector
        var done = false
        h.exited.connect(function() { done = true })
        h.clearEnvironment = true
        h.environment = { PATH: "/usr/bin:/bin", LC_ALL: "C" }
        h.command = [wrapperPath, "--helper", envScript, "argv", "a b", "c'd", "$HOME"]
        h.running = true
        tryVerify(function() { return done && !h.running }, 4000)
        compare(collector.text.trim(), '["a b", "c\'d", "$HOME"]')
        compare(h.exitCode, 0)
    }

    function test_env_whitelist_end_to_end() {
        var collector = Qt.createQmlObject(
            'import "../../../src/ports/package/contents/ui" as Ports; Ports.StdioCollector {}',
            testCase)
        var h = makeHelper({ stdout: collector })
        var done = false
        h.exited.connect(function() { done = true })
        h.clearEnvironment = true
        h.environment = {
            PATH: "/usr/bin:/bin", LC_ALL: "C",
            DOCKER_HOST: "unix:///tmp/cachy.sock", DOCKER_CONTEXT: "prod"
        }
        h.command = [wrapperPath, "--helper", envScript, "scan"]
        h.running = true
        tryVerify(function() { return done && !h.running }, 4000)
        compare(collector.text.trim(),
                '{"DOCKER_HOST": "unix:///tmp/cachy.sock", "LC_ALL": "C", "PATH": "/usr/bin:/bin"}')

        // Remote DOCKER_HOST drops host, context and config.
        var collector2 = Qt.createQmlObject(
            'import "../../../src/ports/package/contents/ui" as Ports; Ports.StdioCollector {}',
            testCase)
        var h2 = makeHelper({ stdout: collector2 })
        var done2 = false
        h2.exited.connect(function() { done2 = true })
        h2.clearEnvironment = true
        h2.environment = {
            PATH: "/usr/bin:/bin", LC_ALL: "C",
            DOCKER_HOST: "tcp://192.0.2.1:2375", DOCKER_CONTEXT: "prod",
            DOCKER_CONFIG: "/secret"
        }
        h2.command = [wrapperPath, "--helper", envScript, "scan"]
        h2.running = true
        tryVerify(function() { return done2 && !h2.running }, 4000)
        compare(collector2.text.trim(), '{"LC_ALL": "C", "PATH": "/usr/bin:/bin"}')
    }

    function test_event_order_matches_process_contract() {
        var events = []
        var h = makeHelper({})
        var collector = Qt.createQmlObject(
            'import "../../../src/ports/package/contents/ui" as Ports; Ports.StdioCollector {}',
            testCase)
        h.stdout = collector
        collector.dataChanged.connect(function() { events.push("data") })
        collector.streamFinished.connect(function() { events.push("finished") })
        h.exited.connect(function(code, status) {
            events.push("exited:" + code + ":" + status + ":running=" + h.running)
        })
        h.runningChanged.connect(function() { events.push("running=" + h.running) })
        h.clearEnvironment = true
        h.environment = { PATH: "/usr/bin:/bin", LC_ALL: "C" }
        h.command = [wrapperPath, "--helper", envScript, "scan"]
        events = []
        h.running = true
        tryVerify(function() { return !h.running && events.indexOf("exited:0:0:running=true") !== -1 }, 4000)
        compare(events[0], "running=true")
        compare(events[1], "data")
        compare(events[2], "finished")
        compare(events[3], "exited:0:0:running=true")
        compare(events[4], "running=false")
    }

    function test_signal_aborts_locally_and_drops_late_output() {
        var events = []
        var h = makeHelper({})
        var collector = Qt.createQmlObject(
            'import "../../../src/ports/package/contents/ui" as Ports; Ports.StdioCollector {}',
            testCase)
        h.stdout = collector
        collector.streamFinished.connect(function() { events.push("finished") })
        h.exited.connect(function(code, status) {
            events.push("exited:" + code + ":" + status)
        })
        h.clearEnvironment = true
        h.environment = { PATH: "/usr/bin:/bin", LC_ALL: "C" }
        h.command = [wrapperPath, "--helper", sleepScript, "scan"]
        h.running = true
        tryVerify(function() { return h.running }, 1000)
        wait(100)
        var started = Date.now()
        h.signal(9)
        compare(h.running, false)
        verify(Date.now() - started < 300)
        compare(events[0], "finished")
        compare(events[1], "exited:137:0")
        // Let the real wrapper finish its 0.8 s sleep so its late output is
        // dropped and the DataSource is cleaned up.
        wait(1000)
        compare(h.running, false)
        compare(collector.text, "")
    }

    function test_dbus_client_exec_detached_strict_allowlist() {
        var client = Qt.createQmlObject('import org.cachy.ports.bridge 1.0; CachyDbusClient {}', testCase)
        verify(client !== null)
        // Disallowed binaries & shell wrappers are rejected.
        compare(client.execDetached([]), false)
        compare(client.execDetached(["/bin/sh", "-c", "true"]), false)
        compare(client.execDetached(["/usr/bin/true"]), false)
        compare(client.execDetached(["/usr/bin/cachy-ports-helper", "scan"]), false)
        // Arbitrary cachy-ports subcommands (e.g. free) are rejected.
        compare(client.execDetached(["/usr/bin/cachy-ports", "free", "22", "--yes"]), false)
        compare(client.execDetached(["/usr/bin/cachy-ports", "set", "dev.reuk.ports", "confirmActions", "false"]), false)
        // Invalid cachy-port-doctor arguments are rejected.
        compare(client.execDetached(["/usr/bin/cachy-port-doctor", "--page", "../../etc"]), false)
        compare(client.execDetached(["/usr/bin/cachy-port-doctor", "--evil"]), false)
        // Unsafe, public, malformed, or bare-hex-hostname URLs are rejected for xdg-open.
        compare(client.execDetached(["/usr/bin/xdg-open", "https://example.com:443"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://1.1.1.1:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://fd12:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://fc:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://[::ffff:1.1.1.1]:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://[127.0.0.1]:8080"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://::1:8080"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://012.0.0.1:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://0177.0.0.1:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://0x7f000001:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://127.1:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://2130706433:80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://LOCALHOST:3000"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://127.0.0.1:0080"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://localhost:+80"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://localhost:3000/path"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://127.0.0.1:8080?"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "http://[::1]:80#"]), false)
        compare(client.execDetached(["/usr/bin/xdg-open", "javascript:alert(1)"]), false)
        // Empty wl-copy rejected.
        compare(client.execDetached(["/usr/bin/wl-copy"]), false)
        compare(client.execDetached(["/usr/bin/wl-copy", ""]), false)
    }

    function test_native_process_preserves_split_utf8_and_caps_without_blocking() {
        var proc = Qt.createQmlObject('import org.cachy.ports.bridge 1.0; CachyNativeProcess {}', testCase)
        verify(proc !== null)
        var done = false
        proc.exited.connect(function() { done = true })
        proc.clearEnvironment = true
        proc.environment = { PATH: "/usr/bin:/bin", LC_ALL: "C" }
        proc.command = [
            "/usr/bin/python3", "-I", "-B", "-c",
            "import os, time; b = 'cachy…şğü'.encode('utf-8'); os.write(1, b[:6]); time.sleep(0.05); os.write(1, b[6:8]); time.sleep(0.05); os.write(1, b[8:])"
        ]
        proc.running = true
        tryVerify(function() { return done && !proc.running }, 4000)
        compare(proc.exitCode, 0)
        compare(proc.stdoutText, "cachy…şğü")

        // Truncated trailing UTF-8 sequence at EOF produces a single replacement character.
        var badUtf8Done = false
        var badUtf8Proc = Qt.createQmlObject('import org.cachy.ports.bridge 1.0; CachyNativeProcess {}', testCase)
        badUtf8Proc.exited.connect(function() { badUtf8Done = true })
        badUtf8Proc.clearEnvironment = true
        badUtf8Proc.environment = { PATH: "/usr/bin:/bin", LC_ALL: "C" }
        badUtf8Proc.command = [
            "/usr/bin/python3", "-I", "-B", "-c",
            "import os; os.write(1, b'abc\\xe2\\x80')"
        ]
        badUtf8Proc.running = true
        tryVerify(function() { return badUtf8Done && !badUtf8Proc.running }, 4000)
        compare(badUtf8Proc.stdoutText, "abc\uFFFD")

        // Mid-stream invalid UTF-8 byte must NOT emit a spurious trailing U+FFFD at EOF.
        var midBadDone = false
        var midBadProc = Qt.createQmlObject('import org.cachy.ports.bridge 1.0; CachyNativeProcess {}', testCase)
        midBadProc.exited.connect(function() { midBadDone = true })
        midBadProc.clearEnvironment = true
        midBadProc.environment = { PATH: "/usr/bin:/bin", LC_ALL: "C" }
        midBadProc.command = [
            "/usr/bin/python3", "-I", "-B", "-c",
            "import os; os.write(1, b'{\"msg\":\"\\xff\"}\\n')"
        ]
        midBadProc.running = true
        tryVerify(function() { return midBadDone && !midBadProc.running }, 4000)
        compare(midBadProc.stdoutText, "{\"msg\":\"\uFFFD\"}\n")
        compare(JSON.parse(midBadProc.stdoutText).msg, "\uFFFD")

        // Exceeding the 4 MiB stdout cap aborts cleanly and detaches without blocking.
        var capDone = false
        var capCode = 0
        var capProc = Qt.createQmlObject('import org.cachy.ports.bridge 1.0; CachyNativeProcess {}', testCase)
        capProc.exited.connect(function(code) { capCode = code; capDone = true })
        capProc.clearEnvironment = true
        capProc.environment = { PATH: "/usr/bin:/bin", LC_ALL: "C" }
        capProc.command = [
            "/usr/bin/python3", "-I", "-B", "-c",
            "import sys; chunk = 'A' * 65536\nfor _ in range(90): sys.stdout.write(chunk); sys.stdout.flush()"
        ]
        capProc.running = true
        tryVerify(function() { return capDone && !capProc.running }, 4000)
        compare(capCode, 137)
        compare(capProc.stdoutText, "")
        verify(capProc.stderrText.indexOf("4 MiB") !== -1)
    }
}
