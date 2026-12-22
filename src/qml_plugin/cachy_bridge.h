#pragma once

#include <QDBusConnection>
#include <QDBusServiceWatcher>
#include <QObject>
#include <QProcess>
#include <QQmlExtensionPlugin>
#include <QStringDecoder>
#include <QVariantList>
#include <QVariantMap>

// Direct QProcess runner for QML (zero /bin/sh, zero plasma5support).
class CachyNativeProcess : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantList command READ command WRITE setCommand NOTIFY commandChanged)
    Q_PROPERTY(bool running READ running WRITE setRunning NOTIFY runningChanged)
    Q_PROPERTY(bool clearEnvironment READ clearEnvironment WRITE setClearEnvironment NOTIFY clearEnvironmentChanged)
    Q_PROPERTY(QVariantMap environment READ environment WRITE setEnvironment NOTIFY environmentChanged)
    Q_PROPERTY(QString stdoutText READ stdoutText NOTIFY stdoutTextChanged)
    Q_PROPERTY(QString stderrText READ stderrText NOTIFY stderrTextChanged)
    Q_PROPERTY(int exitCode READ exitCode NOTIFY exitCodeChanged)
    Q_PROPERTY(int exitStatus READ exitStatus NOTIFY exitStatusChanged)

public:
    explicit CachyNativeProcess(QObject *parent = nullptr);
    ~CachyNativeProcess() override;

    QVariantList command() const { return m_command; }
    void setCommand(const QVariantList &cmd);

    bool running() const { return m_running; }
    void setRunning(bool value);

    bool clearEnvironment() const { return m_clearEnvironment; }
    void setClearEnvironment(bool value);

    QVariantMap environment() const { return m_environment; }
    void setEnvironment(const QVariantMap &env);

    QString stdoutText() const { return m_stdout; }
    QString stderrText() const { return m_stderr; }
    int exitCode() const { return m_exitCode; }
    int exitStatus() const { return m_exitStatus; }

    Q_INVOKABLE void signal(int signum);

signals:
    void commandChanged();
    void runningChanged();
    void clearEnvironmentChanged();
    void environmentChanged();
    void stdoutTextChanged();
    void stderrTextChanged();
    void exitCodeChanged();
    void exitStatusChanged();
    void stdoutChunk(const QString &chunk);
    void exited(int exitCode, int exitStatus);

private:
    void startProcess();
    void detachProcess(QProcess *proc, int stopSignal);
    void finishProcess(int code, int status);

    QProcess *m_proc = nullptr;
    QVariantList m_command;
    bool m_running = false;
    bool m_clearEnvironment = true;
    QVariantMap m_environment;
    QString m_stdout;
    QString m_stderr;
    QStringDecoder m_stdoutDecoder{QStringDecoder::Utf8};
    QStringDecoder m_stderrDecoder{QStringDecoder::Utf8};
    int m_exitCode = 0;
    int m_exitStatus = 0;
    bool m_aborted = false;
};

// Async QtDBus client for org.cachy.Ports1 + zero-shell system helpers.
class CachyDbusClient : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool daemonAvailable READ daemonAvailable NOTIFY daemonAvailableChanged)

public:
    explicit CachyDbusClient(QObject *parent = nullptr);

    bool daemonAvailable() const { return m_daemonAvailable; }

    Q_INVOKABLE void requestScan(bool includeUdp, bool includeDocker, const QString &ignoredPorts);
    Q_INVOKABLE void signalProcess(int pid, double startTicks, const QString &sig);
    Q_INVOKABLE void stopContainer(const QString &containerId);
    Q_INVOKABLE void controlUserService(const QString &unit, const QString &action);
    Q_INVOKABLE void openPortDoctor(const QString &page, const QString &search);
    Q_INVOKABLE void setConfig(const QString &plugin, const QString &key, const QString &value);
    Q_INVOKABLE void notify(const QString &summary, const QString &body, int urgency);

    Q_INVOKABLE QString envVar(const QString &name) const;
    Q_INVOKABLE bool copyText(const QString &text) const;
    Q_INVOKABLE bool execDetached(const QVariantList &argv) const;

signals:
    void daemonAvailableChanged();
    void portsChanged(const QString &payloadJson);
    void scanFinished(const QString &payloadJson, bool ok);
    void actionFinished(const QString &payloadJson, bool ok);
    void configSetFinished(const QString &key, const QString &payloadJson, bool ok);

private slots:
    void onPortsChangedSignal(const QString &payloadJson);
    void refreshAvailability();

private:
    bool m_daemonAvailable = false;
    QDBusServiceWatcher *m_watcher = nullptr;
};

class CachyPortsBridgePlugin : public QQmlExtensionPlugin {
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QQmlExtensionInterface_iid)

public:
    void registerTypes(const char *uri) override;
};
