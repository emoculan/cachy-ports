//! Unified CLI for `cachy-ports`.
//!
//! Subcommands:
//!   ls [--lan] [--vpn] [--udp] [--no-docker] [--json] [--no-color]
//!   who <port> [--json]
//!   free <port> [--force] [--yes] [--json]
//!   watch [--interval <sec>] [--lan] [--udp]
//!   get [--json] [plugin] <key>
//!   set [--json] [plugin] <key> <value>
//!   ports <scan|signal|stop|unit> [args]
//!   doctor <lan|lan-quick|machine|test-sources> [--interface <if>]
//!   daemon
//!   rules [path|show|validate]
//!   completions <bash|zsh|fish>
//!   helper [options] <subcommand>
//!   --version

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, IsTerminal, Write};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::VERSION;
use crate::config::{ConfigError, KNOWN_PLUGINS, get_value, set_value};
use crate::dbus_service;
use crate::doctor;
use crate::helper;
use crate::ports::{self, ListenerJson, OwnerJson};
use crate::rules;

fn format_value(val: &Value, as_json: bool) -> String {
    if as_json {
        return serde_json::to_string(val).unwrap_or_default();
    }
    match val {
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn split_target(args: &[String], setting: bool) -> Result<(Option<&str>, &str, Option<&str>), ConfigError> {
    match args.len() {
        1 => Ok((None, &args[0], None)),
        2 => {
            if setting && !KNOWN_PLUGINS.contains(&args[0].as_str()) {
                Ok((None, &args[0], Some(&args[1])))
            } else if !KNOWN_PLUGINS.contains(&args[0].as_str()) {
                Err(ConfigError(format!("unknown plugin: {}", args[0])))
            } else {
                Ok((Some(&args[0]), &args[1], None))
            }
        }
        3 => {
            if !KNOWN_PLUGINS.contains(&args[0].as_str()) {
                Err(ConfigError(format!("unknown plugin: {}", args[0])))
            } else {
                Ok((Some(&args[0]), &args[1], Some(&args[2])))
            }
        }
        0 => Err(ConfigError("missing setting name".into())),
        _ => Err(ConfigError("too many arguments".into())),
    }
}

fn print_usage(stderr: bool) {
    let msg = "\
usage: cachy-ports <command> [args]

Commands:
  ls [options]                           list listening sockets in a table
  who <port> [--json]                    show who owns a local port
  free <port> [--force] [--yes] [--json] stop/terminate the owner of a port
  watch [--interval N] [--lan] [--udp]   stream live port additions/removals
  get [--json] [plugin] <key>            read one setting
  set [--json] [plugin] <key> <value>    validate and store one setting
  ports <scan|signal|stop|unit> [args]   native Ports backend
  doctor <lan|lan-quick|machine|test-sources> [--interface IF]
                                         native Port Doctor backend
  daemon                                 run org.cachy.Ports1 & KRunner D-Bus daemon
  rules [path|show|validate]             inspect or validate user rules.json
  completions <bash|zsh|fish>            print shell completion script
  helper [options] <subcommand>          bounded helper runner (cachy-ports-helper)
  --version                              print version
";
    if stderr {
        eprint!("{msg}");
    } else {
        print!("{msg}");
    }
}

fn handle_get_set(is_set: bool, rest: &[String]) -> Result<i32, ConfigError> {
    let mut as_json = false;
    let mut positional = Vec::new();
    for arg in rest {
        if arg == "--json" {
            as_json = true;
        } else if arg == "-h" || arg == "--help" {
            print_usage(false);
            return Ok(0);
        } else {
            positional.push(arg.clone());
        }
    }

    if !is_set {
        let (plugin, key, _) = split_target(&positional, false)?;
        let value = get_value(plugin, key)?;
        println!("{}", format_value(&value, as_json));
        return Ok(0);
    }

    let (plugin, key, raw_opt) = split_target(&positional, true)?;
    let Some(raw_str) = raw_opt else {
        return Err(ConfigError("set needs a value".into()));
    };
    let raw_val = if as_json {
        serde_json::from_str::<Value>(raw_str)
            .map_err(|_| ConfigError(format!("invalid JSON value: {raw_str:?}")))?
    } else {
        Value::String(raw_str.to_string())
    };
    let stored = set_value(plugin, key, &raw_val, as_json)?;
    println!("{}", format_value(&stored, as_json));
    Ok(0)
}

fn handle_doctor(rest: &[String]) -> i32 {
    if rest.is_empty() {
        eprintln!("usage: cachy-ports doctor {{lan|lan-quick|machine|test-sources}} [--interface IF]");
        return 2;
    }
    let mode = rest[0].as_str();
    let mut iface: Option<&str> = None;
    let mut i = 1usize;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--interface" && i + 1 < rest.len() {
            iface = Some(rest[i + 1].as_str());
            i += 2;
        } else if let Some(v) = arg.strip_prefix("--interface=") {
            iface = Some(v);
            i += 1;
        } else {
            eprintln!("cachy-ports doctor: unknown argument {arg:?}");
            return 2;
        }
    }

    let out = io::stdout().lock();
    let mut writer = io::BufWriter::new(out);
    let ok = match mode {
        "machine" => serde_json::to_writer(&mut writer, &doctor::machine_payload()),
        "lan" => serde_json::to_writer(&mut writer, &doctor::lan_payload_for_interface(false, iface)),
        "lan-quick" => {
            serde_json::to_writer(&mut writer, &doctor::lan_payload_for_interface(true, iface))
        }
        "test-sources" => serde_json::to_writer(&mut writer, &doctor::test_sources_payload()),
        _ => {
            eprintln!("usage: cachy-ports doctor {{lan|lan-quick|machine|test-sources}}");
            return 2;
        }
    };
    if ok.is_err() || writer.write_all(b"\n").is_err() || writer.flush().is_err() {
        return 1;
    }
    0
}

fn owner_display(l: &ListenerJson) -> (String, String, String) {
    match &l.owner {
        OwnerJson::Process {
            name,
            app,
            unit,
            pid,
            ..
        } => {
            let label = if !app.is_empty() {
                app.clone()
            } else {
                name.clone()
            };
            (label, unit.clone(), format!("PID {pid}"))
        }
        OwnerJson::Container {
            name,
            image,
            runtime,
            ..
        } => {
            let rt = if runtime.is_empty() { "container" } else { runtime };
            (name.clone(), image.clone(), rt.to_string())
        }
        OwnerJson::Unknown { guess, .. } => {
            let label = guess.map(|g| format!("{g}?")).unwrap_or_else(|| "Unknown".into());
            (label, String::new(), "hidden".into())
        }
    }
}

fn handle_ls(rest: &[String]) -> i32 {
    let mut only_lan = false;
    let mut only_vpn = false;
    let mut include_udp = false;
    let mut include_docker = true;
    let mut as_json = false;
    let mut no_color = !io::stdout().is_terminal() || std::env::var_os("NO_COLOR").is_some();

    for arg in rest {
        match arg.as_str() {
            "--lan" => only_lan = true,
            "--vpn" => only_vpn = true,
            "--udp" => include_udp = true,
            "--no-docker" => include_docker = false,
            "--json" => as_json = true,
            "--no-color" => no_color = true,
            "-h" | "--help" => {
                println!("usage: cachy-ports ls [--lan] [--vpn] [--udp] [--no-docker] [--json] [--no-color]");
                return 0;
            }
            other => {
                eprintln!("cachy-ports ls: unknown option {other:?}");
                return 2;
            }
        }
    }

    let env = helper::sanitized_environment(&helper::current_env_map());
    let mut payload = ports::scan(include_udp, include_docker, "", &env);
    if only_lan || only_vpn {
        payload.listeners.retain(|l| {
            (only_lan && l.scope == "network") || (only_vpn && l.scope == "overlay")
        });
    }

    if as_json {
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
        return 0;
    }

    if payload.listeners.is_empty() {
        println!("No matching listening ports.");
        return 0;
    }

    let (bold, red, yellow, cyan, dim, reset) = if no_color {
        ("", "", "", "", "", "")
    } else {
        ("\x1b[1m", "\x1b[31m", "\x1b[33m", "\x1b[36m", "\x1b[2m", "\x1b[0m")
    };

    println!(
        "{bold}{:<7} {:<5} {:<7} {:<16} {:<26} {:<12} BIND{reset}",
        "PORT", "PROTO", "SCOPE", "SERVICE", "APPLICATION", "OWNER"
    );
    for l in &payload.listeners {
        let (app, unit, owner_id) = owner_display(l);
        let svc = l.service.as_deref().unwrap_or("-");
        let (scope_color, scope_text) = match l.scope {
            "network" => (red, "LAN"),
            "overlay" => (yellow, "VPN"),
            _ => (dim, "local"),
        };
        let app_col = if !unit.is_empty() && unit != app {
            format!("{app} ({unit})")
        } else {
            app
        };
        let bind = l.addresses.join(",");
        println!(
            "{cyan}:{:<6}{reset} {:<5} {scope_color}{:<7}{reset} {:<16} {:<26} {:<12} {dim}{}{reset}",
            l.port,
            l.proto,
            scope_text,
            crate::util::truncate(svc, 15),
            crate::util::truncate(&app_col, 25),
            crate::util::truncate(&owner_id, 11),
            bind
        );
    }
    0
}

fn handle_who(rest: &[String]) -> i32 {
    let mut as_json = false;
    let mut port_arg: Option<u16> = None;
    for arg in rest {
        if arg == "--json" {
            as_json = true;
        } else if arg == "-h" || arg == "--help" {
            println!("usage: cachy-ports who <port> [--json]");
            return 0;
        } else if port_arg.is_none() {
            let trimmed = arg.trim_start_matches(':');
            match trimmed.parse::<u16>() {
                Ok(p) if p > 0 => port_arg = Some(p),
                _ => {
                    eprintln!("cachy-ports who: invalid port {arg:?}");
                    return 2;
                }
            }
        }
    }
    let Some(port) = port_arg else {
        eprintln!("usage: cachy-ports who <port> [--json]");
        return 2;
    };

    let env = helper::sanitized_environment(&helper::current_env_map());
    let payload = ports::scan(true, true, "", &env);
    let matches: Vec<&ListenerJson> = payload
        .listeners
        .iter()
        .filter(|l| l.port == port)
        .collect();

    if as_json {
        println!("{}", serde_json::to_string_pretty(&matches).unwrap_or_else(|_| "[]".into()));
        return if matches.is_empty() { 1 } else { 0 };
    }

    if matches.is_empty() {
        println!("Nothing is listening on :{port}.");
        return 1;
    }

    for l in matches {
        let (app, unit, owner_id) = owner_display(l);
        println!(":{port}/{}  {}  [{}]  ({})", l.proto, app, l.scope, owner_id);
        if let Some(svc) = &l.service {
            println!("  service : {svc}");
        }
        if !unit.is_empty() {
            println!("  unit    : {unit}");
        }
        if let Some(url) = &l.url {
            println!("  url     : {url}");
        }
        println!("  bind    : {}", l.addresses.join(", "));
        if let OwnerJson::Process { command, cwd, .. } = &l.owner {
            if !cwd.is_empty() {
                println!("  cwd     : {cwd}");
            }
            if !command.is_empty() {
                println!("  command : {command}");
            }
        }
    }
    0
}

fn handle_free(rest: &[String]) -> i32 {
    let mut force = false;
    let mut yes = false;
    let mut as_json = false;
    let mut port_arg: Option<u16> = None;

    for arg in rest {
        match arg.as_str() {
            "--force" | "-9" | "--kill" => force = true,
            "--yes" | "-y" => yes = true,
            "--json" => as_json = true,
            "-h" | "--help" => {
                println!("usage: cachy-ports free <port> [--force] [--yes] [--json]");
                return 0;
            }
            other if port_arg.is_none() => {
                let trimmed = other.trim_start_matches(':');
                match trimmed.parse::<u16>() {
                    Ok(p) if p > 0 => port_arg = Some(p),
                    _ => {
                        eprintln!("cachy-ports free: invalid port {other:?}");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("cachy-ports free: unknown argument {other:?}");
                return 2;
            }
        }
    }

    let Some(port) = port_arg else {
        eprintln!("usage: cachy-ports free <port> [--force] [--yes] [--json]");
        return 2;
    };

    let env = helper::sanitized_environment(&helper::current_env_map());
    let payload = ports::scan(true, true, "", &env);
    let matches: Vec<&ListenerJson> = payload
        .listeners
        .iter()
        .filter(|l| l.port == port)
        .collect();

    if matches.is_empty() {
        if as_json {
            println!("{}", json!({ "ok": true, "freed": 0, "message": format!("Port :{port} is already free") }));
        } else {
            println!("Port :{port} is already free.");
        }
        return 0;
    }

    if !yes && !io::stdin().is_terminal() {
        let msg = "refusing destructive action in non-interactive mode without --yes";
        if as_json {
            println!("{}", json!({ "ok": false, "actions": [], "errors": [msg] }));
        } else {
            eprintln!("cachy-ports free: {msg}");
        }
        return 2;
    }

    let sig = if force { "kill" } else { "term" };
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut seen_procs: BTreeSet<(i32, u64)> = BTreeSet::new();
    let mut seen_containers: BTreeSet<String> = BTreeSet::new();
    let mut saw_unknown = false;

    for l in matches {
        match &l.owner {
            OwnerJson::Process {
                pid,
                start,
                owned,
                name,
                app,
                ..
            } => {
                if !seen_procs.insert((*pid, *start)) {
                    continue;
                }
                if !*owned || *start == 0 {
                    errors.push(format!("PID {pid} ({name}) is not owned by you; skipping"));
                    continue;
                }
                let label = if !app.is_empty() { app } else { name };
                if !yes && io::stdin().is_terminal() {
                    eprint!(
                        "Send {} to {label} (PID {pid}) on :{port}? [y/N] ",
                        if force { "SIGKILL" } else { "SIGTERM" }
                    );
                    let _ = io::stderr().flush();
                    let mut answer = String::new();
                    let _ = io::stdin().read_line(&mut answer);
                    if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                        errors.push(format!("Skipped PID {pid}"));
                        continue;
                    }
                }
                match ports::signal_pid(*pid, *start, sig) {
                    Ok(()) => results.push(format!("Sent {} to {label} (PID {pid})", if force { "SIGKILL" } else { "SIGTERM" })),
                    Err(e) => errors.push(e),
                }
            }
            OwnerJson::Container { id, name, .. } => {
                if !seen_containers.insert(id.clone()) {
                    continue;
                }
                if !yes && io::stdin().is_terminal() {
                    eprint!("Stop container {name} on :{port}? [y/N] ");
                    let _ = io::stderr().flush();
                    let mut answer = String::new();
                    let _ = io::stdin().read_line(&mut answer);
                    if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                        errors.push(format!("Skipped container {name}"));
                        continue;
                    }
                }
                match ports::stop_docker_container(id, &env) {
                    Ok(()) => results.push(format!("Stopped container {name}")),
                    Err(e) => errors.push(e),
                }
            }
            OwnerJson::Unknown { .. } => {
                if !saw_unknown {
                    saw_unknown = true;
                    errors.push(format!("Owner of :{port} is hidden (root or another user)"));
                }
            }
        }
    }

    if as_json {
        println!(
            "{}",
            json!({
                "ok": errors.is_empty(),
                "actions": results,
                "errors": errors,
            })
        );
    } else {
        for r in &results {
            println!("{r}");
        }
        for e in &errors {
            eprintln!("cachy-ports free: {e}");
        }
    }
    if errors.is_empty() { 0 } else { 1 }
}

fn handle_watch(rest: &[String]) -> i32 {
    let mut interval_sec = 2u64;
    let mut only_lan = false;
    let mut include_udp = false;
    let mut i = 0usize;
    while i < rest.len() {
        match rest[i].as_str() {
            "--lan" => only_lan = true,
            "--udp" => include_udp = true,
            "--interval" if i + 1 < rest.len() => {
                interval_sec = rest[i + 1].parse::<u64>().unwrap_or(2).clamp(1, 300);
                i += 1;
            }
            other if other.starts_with("--interval=") => {
                interval_sec = other["--interval=".len()..]
                    .parse::<u64>()
                    .unwrap_or(2)
                    .clamp(1, 300);
            }
            "-h" | "--help" => {
                println!("usage: cachy-ports watch [--interval SEC] [--lan] [--udp]");
                return 0;
            }
            other => {
                eprintln!("cachy-ports watch: unknown option {other:?}");
                return 2;
            }
        }
        i += 1;
    }

    let env = helper::sanitized_environment(&helper::current_env_map());
    let mut prev: BTreeMap<String, String> = BTreeMap::new();
    let mut first = true;

    loop {
        let payload = ports::scan(include_udp, true, "", &env);
        let mut current: BTreeMap<String, String> = BTreeMap::new();
        for l in &payload.listeners {
            if only_lan && l.scope != "network" {
                continue;
            }
            let (app, _, owner_id) = owner_display(l);
            current.insert(
                l.key.clone(),
                format!(":{}/{}  {}  [{}]  ({})", l.port, l.proto, app, l.scope, owner_id),
            );
        }

        let ts = crate::util::now_iso8601_local();
        let clock = ts.get(11..19).unwrap_or(&ts);
        if first {
            println!("[{clock}] watching {} listening ports (interval {interval_sec}s)", current.len());
            first = false;
        } else {
            for (k, desc) in &current {
                if !prev.contains_key(k) {
                    println!("[{clock}] + {desc}");
                }
            }
            for (k, desc) in &prev {
                if !current.contains_key(k) {
                    println!("[{clock}] - {desc}");
                }
            }
        }
        let _ = io::stdout().flush();
        prev = current;
        thread::sleep(Duration::from_secs(interval_sec));
    }
}

fn handle_rules(rest: &[String]) -> i32 {
    let sub = rest.first().map(String::as_str).unwrap_or("show");
    let path = rules::rules_path();
    match sub {
        "path" => {
            println!("{}", path.display());
            0
        }
        "validate" => match rules::load_rules_from(&path) {
            Ok(r) => {
                println!(
                    "OK: {} ({} custom services, {} watch rules, {} suppressions, {} aliases)",
                    path.display(),
                    r.services.len(),
                    r.watch.rules.len(),
                    r.watch.suppress.len(),
                    r.aliases.len()
                );
                0
            }
            Err(e) => {
                eprintln!("cachy-ports rules: {e}");
                2
            }
        },
        "show" => match rules::load_rules_from(&path) {
            Ok(r) => {
                println!("{}", serde_json::to_string_pretty(&r).unwrap_or_else(|_| "{}".into()));
                0
            }
            Err(e) => {
                eprintln!("cachy-ports rules: {e}");
                2
            }
        },
        other => {
            eprintln!("usage: cachy-ports rules {{path|show|validate}} (got {other:?})");
            2
        }
    }
}

fn handle_completions(rest: &[String]) -> i32 {
    let Some(shell) = rest.first().map(String::as_str) else {
        eprintln!("usage: cachy-ports completions {{bash|zsh|fish}}");
        return 2;
    };
    match shell {
        "bash" => {
            print!(
                r#"_cachy_ports_completions() {{
    local cur prev words cword
    cur="${{COMP_WORDS[COMP_CWORD]}}"
    prev="${{COMP_WORDS[COMP_CWORD-1]}}"
    if [[ ${{COMP_CWORD}} -eq 1 ]]; then
        COMPREPLY=( $(compgen -W "ls who free watch get set ports doctor daemon rules completions helper --version --help" -- "$cur") )
        return
    fi
    case "${{COMP_WORDS[1]}}" in
        ls) COMPREPLY=( $(compgen -W "--lan --vpn --udp --no-docker --json --no-color" -- "$cur") ) ;;
        who) COMPREPLY=( $(compgen -W "--json" -- "$cur") ) ;;
        free) COMPREPLY=( $(compgen -W "--force --yes --json" -- "$cur") ) ;;
        watch) COMPREPLY=( $(compgen -W "--interval --lan --udp" -- "$cur") ) ;;
        doctor) COMPREPLY=( $(compgen -W "lan lan-quick machine test-sources --interface" -- "$cur") ) ;;
        ports) COMPREPLY=( $(compgen -W "scan signal stop unit" -- "$cur") ) ;;
        rules) COMPREPLY=( $(compgen -W "path show validate" -- "$cur") ) ;;
        completions) COMPREPLY=( $(compgen -W "bash zsh fish" -- "$cur") ) ;;
        get|set) COMPREPLY=( $(compgen -W "scanIntervalSec themeMode notificationsEnabled firewallCheck preferredInterface dev.reuk.ports kb2uka.port-doctor --json" -- "$cur") ) ;;
    esac
}}
complete -F _cachy_ports_completions cachy-ports
"#
            );
            0
        }
        "zsh" => {
            print!(
                r#"#compdef cachy-ports

_cachy_ports() {{
    local -a commands
    commands=(
        'ls:List listening ports'
        'who:Show what owns a local port'
        'free:Stop or terminate the owner of a port'
        'watch:Stream live port changes'
        'get:Read a configuration setting'
        'set:Update a configuration setting'
        'ports:Native Ports backend commands'
        'doctor:Native Port Doctor backend commands'
        'daemon:Run D-Bus and KRunner user service'
        'rules:Inspect or validate user rules.json'
        'completions:Generate shell completion script'
        'helper:Run bounded helper wrapper'
    )
    _arguments -C '1:command:->cmd' '*::arg:->args'
    case "$state" in
        cmd) _describe 'command' commands ;;
        args)
            case "${{words[1]}}" in
                ls) _arguments '--lan[LAN-exposed only]' '--vpn[VPN-exposed only]' '--udp[Include UDP]' '--no-docker[Skip containers]' '--json[JSON output]' '--no-color[Disable colors]' ;;
                free) _arguments '--force[Send SIGKILL]' '--yes[Skip confirmation]' '--json[JSON output]' ;;
                doctor) _values 'subcommand' lan lan-quick machine test-sources ;;
                ports) _values 'subcommand' scan signal stop unit ;;
                rules) _values 'subcommand' path show validate ;;
                completions) _values 'shell' bash zsh fish ;;
            esac
            ;;
    esac
}}

_cachy_ports "$@"
"#
            );
            0
        }
        "fish" => {
            print!(
                r#"complete -c cachy-ports -f
complete -c cachy-ports -n "__fish_use_subcommand" -a "ls" -d "List listening ports"
complete -c cachy-ports -n "__fish_use_subcommand" -a "who" -d "Show what owns a local port"
complete -c cachy-ports -n "__fish_use_subcommand" -a "free" -d "Stop or terminate the owner of a port"
complete -c cachy-ports -n "__fish_use_subcommand" -a "watch" -d "Stream live port changes"
complete -c cachy-ports -n "__fish_use_subcommand" -a "get" -d "Read a setting"
complete -c cachy-ports -n "__fish_use_subcommand" -a "set" -d "Write a setting"
complete -c cachy-ports -n "__fish_use_subcommand" -a "ports" -d "Native Ports backend"
complete -c cachy-ports -n "__fish_use_subcommand" -a "doctor" -d "Native Port Doctor backend"
complete -c cachy-ports -n "__fish_use_subcommand" -a "daemon" -d "Run D-Bus + KRunner user service"
complete -c cachy-ports -n "__fish_use_subcommand" -a "rules" -d "Inspect or validate rules.json"
complete -c cachy-ports -n "__fish_use_subcommand" -a "completions" -d "Generate shell completions"
complete -c cachy-ports -n "__fish_seen_subcommand_from ls" -l lan -d "LAN-exposed only"
complete -c cachy-ports -n "__fish_seen_subcommand_from ls" -l vpn -d "VPN-exposed only"
complete -c cachy-ports -n "__fish_seen_subcommand_from ls" -l udp -d "Include UDP"
complete -c cachy-ports -n "__fish_seen_subcommand_from ls" -l no-docker -d "Skip containers"
complete -c cachy-ports -n "__fish_seen_subcommand_from ls" -l json -d "JSON output"
complete -c cachy-ports -n "__fish_seen_subcommand_from free" -l force -d "Send SIGKILL"
complete -c cachy-ports -n "__fish_seen_subcommand_from free" -l yes -d "Skip confirmation"
complete -c cachy-ports -n "__fish_seen_subcommand_from doctor" -a "lan lan-quick machine test-sources"
complete -c cachy-ports -n "__fish_seen_subcommand_from rules" -a "path show validate"
complete -c cachy-ports -n "__fish_seen_subcommand_from completions" -a "bash zsh fish"
"#
            );
            0
        }
        other => {
            eprintln!("cachy-ports completions: unsupported shell {other:?}");
            2
        }
    }
}

pub fn run(args: &[String]) -> i32 {
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage(true);
        return 2;
    };
    match cmd {
        "--version" | "-V" => {
            println!("cachy-ports {VERSION}");
            0
        }
        "-h" | "--help" => {
            print_usage(false);
            0
        }
        "ls" => handle_ls(&args[1..]),
        "who" => handle_who(&args[1..]),
        "free" => handle_free(&args[1..]),
        "watch" => handle_watch(&args[1..]),
        "get" => match handle_get_set(false, &args[1..]) {
            Ok(code) => code,
            Err(err) => {
                eprintln!("cachy-ports: {err}");
                2
            }
        },
        "set" => match handle_get_set(true, &args[1..]) {
            Ok(code) => code,
            Err(err) => {
                eprintln!("cachy-ports: {err}");
                2
            }
        },
        "ports" => {
            let env_map = helper::sanitized_environment(&helper::current_env_map());
            let rest: Vec<&str> = args[1..].iter().map(String::as_str).collect();
            let scan = rest.first().copied() == Some("scan");
            let timeout = Duration::from_secs_f64(if scan {
                helper::SCAN_TIMEOUT_SEC
            } else {
                helper::ACTION_TIMEOUT_SEC
            });
            helper::run_native_bounded(&rest, &env_map, timeout, scan)
        }
        "doctor" => handle_doctor(&args[1..]),
        "daemon" => match dbus_service::run_daemon() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("cachy-ports daemon: {e}");
                1
            }
        },
        "rules" => handle_rules(&args[1..]),
        "completions" => handle_completions(&args[1..]),
        "helper" => helper::run(&args[1..]),
        other => {
            eprintln!("cachy-ports: unknown command {other:?}");
            print_usage(true);
            2
        }
    }
}
