import QtQuick
import QtTest
import org.kde.plasma.plasma5support as P5S

TestCase {
    name: "ExecDataSource"
    P5S.DataSource {
        id: ds
        engine: "executable"
        connectedSources: ["sh -c 'echo probe_ok; echo err_line >&2'"]
    }
    function test_exec() {
        tryVerify(function() { return ds.valid && ds.data && Object.keys(ds.data).length > 0 }, 4000)
        wait(1000)
        console.log("DS_KEYS", JSON.stringify(Object.keys(ds.data)))
        console.log("DS_DATA", JSON.stringify(ds.data))
    }
}
