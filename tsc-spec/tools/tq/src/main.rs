//! tq — trace query. Prints SUMMARIES of .otst hook logs (counts, arg ranges,
//! call order). By design it never prints raw records.

mod format;

use format::{Kind, Record, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
tq — summarise .otst hook logs (never prints raw records)

USAGE:
  tq files   <path>                           per-file record counts and duration
  tq summary <path> [--script TAG]            per-hook calls/returns and timing
  tq args    <path> <hook> [--ret] [--where N=VALUE,...] [--script TAG]
                                              per-argument types and ranges
  tq order   <path> [--top N] [--hook NAME] [--script TAG]
                                              first-seen order, transitions, and
                                              script order within a ScriptTick
  tq track   <path> <hook> [--min X] [--top N] [--script TAG]
                                              how a value moves over time: one line per
                                              movement, per script and string arguments;
                                              --min ignores changes smaller than X
  tq series  <path> <column>... [--every S] [--from S] [--to S] [--script TAG]
                                              values side by side, one line per S seconds
                                              (last value in each); a column is
                                              HOOK[/ARG][:ret][:rate], where ARG is a string
                                              argument of the call, :ret reads the returned
                                              value and :rate gives its change per second
  tq register <path> [--top N] [--script TAG]
                                              which functions each object type offers, and
                                              to which scripts (from Register records)
  tq strings <path> <hook> <prefix>           every different string argument that starts
                                              with the prefix, uncut
  tq demo    <out.otst> [--tagged]            write a synthetic trace for testing

<path> is a .otst file or a directory (all *.otst inside are aggregated).
TAG is a full script tag such as 12:Class47_EngineScript (0: = no script).
Tags are numbered per capture, so use --script on one file, not a directory.";

/// Longest string value shown in `args` top-values lists.
const MAX_STR: usize = 32;
/// Most script tags listed when --script matches nothing.
const MAX_TAGS: usize = 40;
/// Most distinct script orders shown by `order`.
const MAX_ORDERS: usize = 5;
/// Tag of records that belong to no script.
const NO_SCRIPT: &str = "0:";
/// Labels logged as a call only, so they never open a nesting level.
const CALL_ONLY: [&str; 3] = ["Lookup", "Register", "ScriptClose"];

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tq: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(argv: &[String]) -> Result<(), String> {
    let (cmd, rest) = argv.split_first().ok_or(USAGE)?;
    let allowed: &[&str] = match cmd.as_str() {
        "summary" => &["--script"],
        "args" => &["--ret", "--where", "--script"],
        "order" => &["--top", "--hook", "--script"],
        "track" => &["--min", "--top", "--script"],
        "series" => &["--every", "--from", "--to", "--script"],
        "register" => &["--top", "--script"],
        "strings" => &["--script"],
        "demo" => &["--tagged"],
        _ => &[],
    };
    let mut pos: Vec<&str> = Vec::new();
    let mut opts: HashMap<&str, &str> = HashMap::new();
    let mut it = rest.iter().map(String::as_str);
    while let Some(a) = it.next() {
        if !a.starts_with("--") {
            pos.push(a);
        } else if !allowed.contains(&a) {
            return Err(format!("{cmd}: unknown option '{a}'"));
        } else if a == "--ret" || a == "--tagged" {
            opts.insert(a, "");
        } else {
            opts.insert(a, it.next().ok_or(format!("{a} expects a value"))?);
        }
    }
    let path = || pos.first().map(PathBuf::from).ok_or(USAGE.to_string());
    let script = opts.get("--script").copied();
    let top = |default: usize| match opts.get("--top") {
        Some(n) => n.parse().map_err(|_| "--top expects a number".to_string()),
        None => Ok(default),
    };

    match cmd.as_str() {
        "files" => cmd_files(&path()?),
        "summary" => cmd_summary(&load(&path()?, script)?, script),
        "args" => {
            let hook = pos.get(1).ok_or("args: missing <hook>")?;
            let wanted = opts.get("--where").map(|w| parse_where(w)).transpose()?;
            cmd_args(&load(&path()?, script)?, script, hook, opts.contains_key("--ret"), wanted)
        }
        "track" => {
            let hook = pos.get(1).ok_or("track: missing <hook>")?;
            let min = match opts.get("--min") {
                Some(x) => x.parse().map_err(|_| "--min expects a number")?,
                None => 0.0,
            };
            cmd_track(&load(&path()?, script)?, script, hook, min, top(60)?)
        }
        "series" => {
            let secs = |name: &str, default: f64| match opts.get(name) {
                Some(x) => x.parse::<f64>().map_err(|_| format!("{name} expects seconds")),
                None => Ok(default),
            };
            let (every, from, to) = (secs("--every", 1.0)?, secs("--from", 0.0)?, secs("--to", f64::INFINITY)?);
            if !(every > 0.0) {
                return Err("--every must be above 0".into());
            }
            let cols: Vec<Column> = pos.iter().skip(1).map(|c| Column::parse(c)).collect::<Result<_, _>>()?;
            if cols.is_empty() {
                return Err("series: missing <column>".into());
            }
            cmd_series(&load(&path()?, script)?, script, &cols, every, from, to)
        }
        "order" => {
            let top = top(15)?;
            cmd_order(&load(&path()?, script)?, script, top, opts.get("--hook").copied())
        }
        "register" => cmd_register(&load(&path()?, script)?, script, top(12)?),
        "strings" => {
            let hook = pos.get(1).ok_or("strings: missing <hook>")?;
            let prefix = pos.get(2).ok_or("strings: missing <prefix>")?;
            cmd_strings(&load(&path()?, script)?, script, hook, prefix)
        }
        "demo" => cmd_demo(&path()?, opts.contains_key("--tagged")),
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command '{other}'\n\n{USAGE}")),
    }
}

// ---------- loading ----------

fn trace_files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.is_dir() {
        let mut v: Vec<PathBuf> = std::fs::read_dir(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "otst"))
            .collect();
        v.sort();
        if v.is_empty() {
            return Err(format!("{}: no .otst files", path.display()));
        }
        Ok(v)
    } else {
        Ok(vec![path.to_path_buf()])
    }
}

fn load_one(p: &Path) -> Result<format::Parsed, String> {
    let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let parsed = format::parse(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    if let Some(i) = parsed.stopped_at {
        eprintln!(
            "warning: {}: stopped at record #{i} ({} bytes unparsed, likely truncated)",
            p.display(),
            parsed.trailing_bytes
        );
    }
    Ok(parsed)
}

/// One capture. Script tags and timestamps only have meaning within a capture.
struct Trace {
    tagged: bool,
    records: Vec<Record>,
}

impl Trace {
    /// Script tag of a record; None if the capture has no tags.
    fn tag<'a>(&self, r: &'a Record) -> Option<&'a str> {
        match r.args.first() {
            Some(Value::Str(s)) if self.tagged => Some(s),
            _ => None,
        }
    }

    /// Distinct tags of real scripts, in numeric order.
    fn scripts(&self) -> Vec<&str> {
        let set: BTreeSet<&str> =
            self.records.iter().filter_map(|r| self.tag(r)).filter(|t| *t != NO_SCRIPT).collect();
        let mut v: Vec<&str> = set.into_iter().collect();
        v.sort_by_key(|t| t.split(':').next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(u64::MAX));
        v
    }
}

/// Every capture under `path`. Fails if `script` is given but never occurs.
fn load(path: &Path, script: Option<&str>) -> Result<Vec<Trace>, String> {
    let mut all = Vec::new();
    for f in trace_files(path)? {
        let p = load_one(&f)?;
        let t = Trace { tagged: p.tagged, records: p.records };
        let bad = t.records.iter().filter(|r| t.tagged && t.tag(r).is_none()).count();
        if bad > 0 {
            eprintln!("warning: {}: {bad} records lack the script tag the header promises", f.display());
        }
        all.push(t);
    }
    if let Some(s) = script {
        check_script(&all, s)?;
    }
    Ok(all)
}

fn check_script(traces: &[Trace], script: &str) -> Result<(), String> {
    if !traces.iter().any(|t| t.tagged) {
        return Err("--script: this trace has no script tags (header flags bit 0 is 0)".into());
    }
    match select(traces, Some(script)).next() {
        Some(_) => Ok(()),
        None => {
            let tags: Vec<&str> = traces.iter().flat_map(|t| t.scripts()).collect();
            // Tags carry a number, so a name alone never selects: list what holds it.
            let named: Vec<&str> = tags.iter().copied().filter(|tag| tag.contains(script)).collect();
            let listed = if named.is_empty() { &tags } else { &named };
            let more = if listed.len() > MAX_TAGS { ", …" } else { "" };
            let shown = listed[..listed.len().min(MAX_TAGS)].join(", ");
            Err(format!("no records for script '{script}'; {} scripts: {shown}{more}", tags.len()))
        }
    }
}

/// Records with their capture index and script tag, limited to `script` if given.
fn select<'a>(
    traces: &'a [Trace],
    script: Option<&'a str>,
) -> impl Iterator<Item = (usize, Option<&'a str>, &'a Record)> {
    traces
        .iter()
        .enumerate()
        .flat_map(|(i, t)| t.records.iter().map(move |r| (i, t.tag(r), r)))
        .filter(move |(_, tag, _)| script.is_none() || *tag == script)
}

/// One stream of events: capture, thread, script. Gaps and transitions never cross streams.
type Stream<'a> = (usize, u32, Option<&'a str>);

// ---------- helpers ----------

fn fmt_us(us: u64) -> String {
    if us >= 1_000_000 {
        format!("{:.3}s", us as f64 / 1e6)
    } else if us >= 1_000 {
        format!("{:.3}ms", us as f64 / 1e3)
    } else {
        format!("{us}us")
    }
}

/// Heading suffix naming the script a result is limited to.
fn only(script: Option<&str>) -> String {
    script.map(|s| format!(", script {s} only")).unwrap_or_default()
}

fn fmt_num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{x:.0}")
    } else {
        format!("{x:.6}")
    }
}

#[derive(Default)]
struct Stat {
    n: u64,
    min: f64,
    max: f64,
    sum: f64,
}

impl Stat {
    fn add(&mut self, x: f64) {
        if self.n == 0 {
            self.min = x;
            self.max = x;
        } else {
            self.min = self.min.min(x);
            self.max = self.max.max(x);
        }
        self.n += 1;
        self.sum += x;
    }
    fn mean(&self) -> f64 {
        if self.n == 0 { 0.0 } else { self.sum / self.n as f64 }
    }
}

// ---------- commands ----------

fn cmd_files(path: &Path) -> Result<(), String> {
    println!("{:<40} {:>9} {:>6} {:>7} {:>12} {:>8}", "file", "records", "hooks", "scripts", "duration", "status");
    for f in trace_files(path)? {
        let p = load_one(&f)?;
        let status = if p.stopped_at.is_some() { "TRUNC" } else { "ok" };
        let t = Trace { tagged: p.tagged, records: p.records };
        let hooks: HashSet<&str> =
            t.records.iter().map(|r| r.name.as_str()).collect();
        let dur = match (t.records.iter().map(|r| r.t_us).min(), t.records.iter().map(|r| r.t_us).max()) {
            (Some(a), Some(b)) => fmt_us(b - a),
            _ => "-".into(),
        };
        let name = f.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let scripts = if t.tagged { t.scripts().len().to_string() } else { "-".into() };
        println!("{:<40} {:>9} {:>6} {:>7} {:>12} {:>8}", name, t.records.len(), hooks.len(), scripts, dur, status);
    }
    Ok(())
}

#[derive(Default)]
struct HookSum<'a> {
    calls: u64,
    rets: u64,
    argc_min: usize,
    argc_max: usize,
    first: u64,
    last: u64,
    threads: BTreeSet<u32>,
    scripts: HashSet<(usize, &'a str)>,
    prev_call: HashMap<Stream<'a>, u64>,
    interval: Stat,
}

fn summarise<'a>(traces: &'a [Trace], script: Option<&'a str>) -> BTreeMap<&'a str, HookSum<'a>> {
    let mut by: BTreeMap<&str, HookSum> = BTreeMap::new();
    for (file, tag, r) in select(traces, script) {
        let h = by.entry(&r.name).or_default();
        let total = h.calls + h.rets;
        if total == 0 {
            h.first = r.t_us;
            h.argc_min = r.args.len();
        }
        h.first = h.first.min(r.t_us);
        h.last = h.last.max(r.t_us);
        h.threads.insert(r.tid);
        if let Some(t) = tag.filter(|t| *t != NO_SCRIPT) {
            h.scripts.insert((file, t));
        }
        match r.kind {
            Kind::Call => {
                h.calls += 1;
                h.argc_min = h.argc_min.min(r.args.len());
                h.argc_max = h.argc_max.max(r.args.len());
                if let Some(prev) = h.prev_call.insert((file, r.tid, tag), r.t_us) {
                    h.interval.add(r.t_us.saturating_sub(prev) as f64);
                }
            }
            Kind::Return => h.rets += 1,
        }
    }
    by
}

fn cmd_summary(traces: &[Trace], script: Option<&str>) -> Result<(), String> {
    let by = summarise(traces, script);
    let n: u64 = by.values().map(|h| h.calls + h.rets).sum();
    let tagged = traces.iter().any(|t| t.tagged);
    println!("{n} records, {} hooks{}", by.len(), only(script));
    if tagged {
        println!("gaps are between calls from the same script");
    }
    println!();
    println!(
        "{:<28} {:>8} {:>8} {:>6} {:>4} {:>4} {:>11} {:>11} {:>11} {:>11}",
        "hook", "calls", "returns", "argc", "thr", "scr", "first", "last", "mean_gap", "min_gap"
    );
    for (name, h) in &by {
        let argc = if h.calls == 0 {
            "-".into()
        } else if h.argc_min == h.argc_max {
            h.argc_min.to_string()
        } else {
            format!("{}-{}", h.argc_min, h.argc_max)
        };
        let scr = if tagged { h.scripts.len().to_string() } else { "-".into() };
        let (mg, ming) = if h.interval.n > 0 {
            (fmt_us(h.interval.mean() as u64), fmt_us(h.interval.min as u64))
        } else {
            ("-".into(), "-".into())
        };
        println!(
            "{:<28} {:>8} {:>8} {:>6} {:>4} {:>4} {:>11} {:>11} {:>11} {:>11}",
            name, h.calls, h.rets, argc, h.threads.len(), scr, fmt_us(h.first), fmt_us(h.last), mg, ming
        );
    }
    Ok(())
}

#[derive(Default)]
struct ArgSum {
    types: BTreeMap<&'static str, u64>,
    num: Stat,
    trues: u64,
    falses: u64,
    strs: HashMap<String, u64>,
}

/// `--where N=VALUE,...`: only the records whose arguments N are those values.
fn parse_where(text: &str) -> Result<Vec<(usize, &str)>, String> {
    text.split(',')
        .map(|one| {
            let (at, value) = one.split_once('=')?;
            Some((at.parse().ok()?, value))
        })
        .collect::<Option<_>>()
        .ok_or_else(|| "--where expects N=VALUE,...".to_owned())
}

fn matches(value: &Value, wanted: &str) -> bool {
    let number = || wanted.parse::<f64>().ok();
    match value {
        Value::Str(s) => s == wanted,
        Value::Int(x) => number() == Some(*x as f64),
        Value::Float(x) => number() == Some(*x),
        Value::Bool(b) => wanted.parse() == Ok(*b),
        Value::Nil => wanted == "nil",
    }
}

fn cmd_args(
    traces: &[Trace],
    script: Option<&str>,
    hook: &str,
    ret: bool,
    wanted: Option<Vec<(usize, &str)>>,
) -> Result<(), String> {
    let want = if ret { Kind::Return } else { Kind::Call };
    let mut cols: Vec<ArgSum> = Vec::new();
    let mut n = 0u64;
    let mut times: Option<(u64, u64)> = None;
    let chosen = select(traces, script)
        .filter(|(_, _, r)| r.name == hook && r.kind == want)
        .filter(|(_, _, r)| {
            wanted.iter().flatten().all(|&(at, value)| {
                r.args.get(at).is_some_and(|a| matches(a, value))
            })
        });
    for (_, _, r) in chosen {
        n += 1;
        times = Some(times.map_or((r.t_us, r.t_us), |(a, b)| (a.min(r.t_us), b.max(r.t_us))));
        if cols.len() < r.args.len() {
            cols.resize_with(r.args.len(), Default::default);
        }
        for (i, v) in r.args.iter().enumerate() {
            let c = &mut cols[i];
            *c.types.entry(v.type_name()).or_default() += 1;
            match v {
                Value::Int(x) => c.num.add(*x as f64),
                Value::Float(x) if x.is_finite() => c.num.add(*x),
                Value::Bool(true) => c.trues += 1,
                Value::Bool(false) => c.falses += 1,
                Value::Str(s) => *c.strs.entry(s.clone()).or_default() += 1,
                _ => {}
            }
        }
    }
    if n == 0 {
        return Err(format!("no {} records for hook '{hook}'{}", if ret { "return" } else { "call" }, only(script)));
    }
    println!("{hook} ({}) — {n} records{}\n", if ret { "return values" } else { "call args" }, only(script));
    if let Some((first, last)) = times {
        println!("first at {}, last at {}\n", fmt_us(first), fmt_us(last));
    }
    let tagged = traces.iter().any(|t| t.tagged);
    for (i, c) in cols.iter().enumerate() {
        let types: Vec<String> = c.types.iter().map(|(t, k)| format!("{t}×{k}")).collect();
        let note = if i == 0 && tagged { " (script tag)" } else { "" };
        println!("arg{i}{note}: {}", types.join(" "));
        let missing = n - c.types.values().sum::<u64>();
        if missing > 0 {
            println!("  absent in {missing} records");
        }
        if c.num.n > 0 {
            println!(
                "  numeric: min {}  max {}  mean {}",
                fmt_num(c.num.min), fmt_num(c.num.max), fmt_num(c.num.mean())
            );
        }
        if c.trues + c.falses > 0 {
            println!("  bool: true {}  false {}", c.trues, c.falses);
        }
        if !c.strs.is_empty() {
            let mut top: Vec<(&String, &u64)> = c.strs.iter().collect();
            top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            let shown: Vec<String> = top
                .iter()
                .take(5)
                .map(|(s, k)| {
                    let t: String = s.chars().take(MAX_STR).collect();
                    let ell = if s.chars().count() > MAX_STR { "…" } else { "" };
                    format!("\"{t}{ell}\"×{k}")
                })
                .collect();
            println!("  strings: {} distinct; top: {}", c.strs.len(), shown.join(", "));
        }
    }
    Ok(())
}

#[derive(Default)]
struct Offered<'a> {
    names: BTreeSet<&'a str>,
    /// File stem -> its scripts (capture and tag).
    scripts: BTreeMap<&'a str, BTreeSet<(usize, &'a str)>>,
}

/// Object type -> what its table holds and which scripts saw it.
fn offered<'a>(traces: &'a [Trace], script: Option<&'a str>) -> BTreeMap<&'a str, Offered<'a>> {
    let mut types: BTreeMap<&str, Offered> = BTreeMap::new();
    for (i, tag, r) in select(traces, script).filter(|(_, _, r)| r.name == "Register") {
        let (Some(tag), [_, Value::Str(object), Value::Str(name)]) = (tag, r.args.as_slice()) else {
            continue;
        };
        let o = types.entry(object).or_default();
        o.names.insert(name);
        let stem = tag.split_once(':').map_or(tag, |(_, stem)| stem);
        o.scripts.entry(stem).or_default().insert((i, tag));
    }
    types
}

fn cmd_register(traces: &[Trace], script: Option<&str>, top: usize) -> Result<(), String> {
    let types = offered(traces, script);
    if types.is_empty() {
        return Err(format!("no Register records{}", only(script)));
    }
    for (object, o) in types {
        let total: usize = o.scripts.values().map(BTreeSet::len).sum();
        println!("{object} — {} functions, {total} scripts", o.names.len());
        println!("  functions: {}", o.names.into_iter().collect::<Vec<_>>().join(", "));
        let mut stems: Vec<(&str, usize)> = o.scripts.iter().map(|(s, t)| (*s, t.len())).collect();
        stems.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let more = stems.len().saturating_sub(top);
        let shown: Vec<String> = stems.iter().take(top).map(|(s, n)| format!("{s}×{n}")).collect();
        let more = if more > 0 { format!(" (+{more} more)") } else { String::new() };
        println!("  scripts: {}{more}\n", shown.join(", "));
    }
    Ok(())
}

fn cmd_strings(traces: &[Trace], script: Option<&str>, hook: &str, prefix: &str) -> Result<(), String> {
    let mut seen: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (_, tag, r) in select(traces, script).filter(|(_, _, r)| r.name == hook && r.kind == Kind::Call) {
        for a in &r.args {
            if let Value::Str(s) = a
                && s.starts_with(prefix)
            {
                seen.entry(s).or_default().insert(tag.unwrap_or(NO_SCRIPT));
            }
        }
    }
    if seen.is_empty() {
        return Err(format!("no string argument of '{hook}' starts with '{prefix}'{}", only(script)));
    }
    for (s, tags) in seen {
        println!("{s}  ({} scripts)", tags.len());
    }
    Ok(())
}

/// What ran directly inside one ScriptTick: (script tag, callback) in order.
type TickOrder<'a> = Vec<(&'a str, &'a str)>;

#[derive(Default)]
struct TickSum<'a> {
    /// Finished ticks per phase (arg1): all, and those that ran a script.
    phases: BTreeMap<String, (u64, u64)>,
    /// Per capture, phase and order: number of ticks, time of the first.
    orders: HashMap<(usize, String, TickOrder<'a>), (u64, u64)>,
    /// Ticks in which a directly called callback has no return record.
    lost_return: u64,
    /// Ticks that never returned.
    unfinished: u64,
}

struct Frame<'a> {
    name: &'a str,
    tag: &'a str,
    /// Set for ScriptTick only: phase, start time, what ran so far.
    tick: Option<(String, u64, TickOrder<'a>)>,
}

fn tick_orders(traces: &[Trace]) -> TickSum<'_> {
    let mut sum = TickSum::default();
    for (file, t) in traces.iter().enumerate().filter(|(_, t)| t.tagged) {
        let mut stacks: HashMap<u32, Vec<Frame>> = HashMap::new();
        for r in &t.records {
            let name = r.name.as_str();
            let Some(tag) = t.tag(r) else { continue };
            if CALL_ONLY.contains(&name) {
                continue;
            }
            let stack = stacks.entry(r.tid).or_default();
            if r.kind == Kind::Call {
                // Only direct children count: deeper calls are one script calling another.
                if tag != NO_SCRIPT
                    && let Some((_, _, ran)) = stack.last_mut().and_then(|f| f.tick.as_mut())
                {
                    ran.push((tag, name));
                }
                let tick = (name == "ScriptTick").then(|| {
                    let phase = match r.args.get(1) {
                        Some(Value::Int(x)) => x.to_string(),
                        Some(Value::Float(x)) => fmt_num(*x),
                        _ => "?".into(),
                    };
                    (phase, r.t_us, Vec::new())
                });
                stack.push(Frame { name, tag, tick });
            } else if let Some(i) = stack.iter().rposition(|f| f.name == name && f.tag == tag) {
                // Calls above the match were jumped over by a Lua error.
                let lost = stack.len() > i + 1;
                sum.unfinished += stack.drain(i + 1..).filter(|f| f.tick.is_some()).count() as u64;
                if let Some((phase, start, ran)) = stack.pop().and_then(|f| f.tick) {
                    sum.lost_return += lost as u64;
                    let p = sum.phases.entry(phase.clone()).or_default();
                    p.0 += 1;
                    if !ran.is_empty() {
                        p.1 += 1;
                        sum.orders.entry((file, phase, ran)).or_insert((0, start)).0 += 1;
                    }
                }
            }
        }
        sum.unfinished += stacks.values().flatten().filter(|f| f.tick.is_some()).count() as u64;
    }
    sum
}

fn print_ticks(traces: &[Trace], script: Option<&str>, top: usize) {
    let sum = tick_orders(traces);
    if sum.phases.is_empty() && sum.unfinished == 0 {
        return;
    }
    println!("\nscript order within ScriptTick:");
    for (phase, (all, ran)) in &sum.phases {
        println!("  phase {phase}: {all} ticks, {ran} ran scripts");
    }
    if sum.lost_return > 0 {
        println!("  warning: {} ticks contain a call with no return; their order may be incomplete", sum.lost_return);
    }
    if sum.unfinished > 0 {
        println!("  warning: {} ticks never returned; not counted", sum.unfinished);
    }

    if let Some(s) = script {
        // Where this script comes in each tick.
        let mut at: BTreeMap<(&str, &str, usize, usize), u64> = BTreeMap::new();
        for ((_, phase, ran), (k, _)) in &sum.orders {
            for (i, (_, cb)) in ran.iter().enumerate().filter(|(_, (tag, _))| *tag == s) {
                *at.entry((phase, cb, i + 1, ran.len())).or_default() += k;
            }
        }
        let mut v: Vec<_> = at.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        println!("  places of {s}: {} distinct", v.len());
        for ((phase, cb, i, n), k) in v.into_iter().take(top) {
            println!("  {k:>8}  phase {phase}: {cb} is call {i} of {n}");
        }
        return;
    }

    let mut v: Vec<_> = sum.orders.iter().collect();
    v.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.1.1.cmp(&b.1.1)).then(a.0.cmp(b.0)));
    println!("  distinct orders: {}, showing {}", v.len(), v.len().min(MAX_ORDERS));
    for ((_, phase, ran), (k, first)) in v.into_iter().take(MAX_ORDERS) {
        println!("  {k:>8}  phase {phase}, {} calls, first at {}", ran.len(), fmt_us(*first));
        for (i, (tag, cb)) in ran.iter().take(top).enumerate() {
            println!("            {:>3}. {tag} {cb}", i + 1);
        }
        if ran.len() > top {
            println!("            … {} more (raise --top)", ran.len() - top);
        }
    }
}

/// Transitions between consecutive calls in the same stream.
fn transitions<'a>(
    traces: &'a [Trace],
    script: Option<&'a str>,
    hook: Option<&str>,
) -> HashMap<(&'a str, &'a str), u64> {
    let mut last: HashMap<Stream, &str> = HashMap::new();
    let mut trans: HashMap<(&str, &str), u64> = HashMap::new();
    for (file, tag, r) in select(traces, script).filter(|(_, _, r)| r.kind == Kind::Call) {
        if let Some(prev) = last.insert((file, r.tid, tag), &r.name)
            && hook.is_none_or(|h| h == prev || h == r.name)
        {
            *trans.entry((prev, &r.name)).or_default() += 1;
        }
    }
    trans
}

fn cmd_order(traces: &[Trace], script: Option<&str>, top: usize, hook: Option<&str>) -> Result<(), String> {
    // First-seen order of hooks (calls only).
    let mut seen: Vec<(&str, u64)> = Vec::new();
    for (_, _, r) in select(traces, script).filter(|(_, _, r)| r.kind == Kind::Call) {
        if !seen.iter().any(|(n, _)| *n == r.name) {
            seen.push((&r.name, r.t_us));
        }
    }
    println!("first-seen order (calls{}):", only(script));
    for (i, (n, t)) in seen.iter().enumerate() {
        println!("  {:>3}. {:<28} at {}", i + 1, n, fmt_us(*t));
    }

    let mut t: Vec<_> = transitions(traces, script, hook).into_iter().collect();
    t.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    println!(
        "\ntop transitions (same thread{}{}): {} distinct",
        if traces.iter().any(|t| t.tagged) { " and script" } else { "" },
        hook.map(|h| format!(", involving {h}")).unwrap_or_default(),
        t.len()
    );
    for ((a, b), k) in t.into_iter().take(top) {
        println!("  {:>8}  {} → {}", k, a, b);
    }

    print_ticks(traces, script, top);
    Ok(())
}

/// A pause longer than this ends a movement.
const MOVE_GAP_US: u64 = 300_000;

/// A value changing in one direction without a pause.
#[derive(Debug, PartialEq)]
struct Move {
    start: u64,
    end: u64,
    /// The value before the movement; None if it was not known yet.
    from: Option<f64>,
    to: f64,
    changes: u64,
}

/// Capture, script and string arguments -> movements of the last numeric argument.
type Tracks<'a> = BTreeMap<(usize, Option<&'a str>, String), Vec<Move>>;

fn tracks<'a>(traces: &'a [Trace], script: Option<&'a str>, hook: &str, min: f64) -> Tracks<'a> {
    let mut out = Tracks::new();
    for (file, tag, r) in select(traces, script) {
        if r.name != hook || r.kind != Kind::Call {
            continue;
        }
        let args = &r.args[tag.is_some() as usize..];
        let Some(x) = args.iter().rev().find_map(|a| match a {
            Value::Float(x) => Some(*x),
            Value::Int(x) => Some(*x as f64),
            _ => None,
        }) else {
            continue;
        };
        let names: Vec<&str> =
            args.iter().filter_map(|a| if let Value::Str(s) = a { Some(s.as_str()) } else { None }).collect();
        let moves = out.entry((file, tag, names.join(" "))).or_default();
        let last = moves.last_mut();
        let before = last.as_ref().map(|m| m.to);
        if before.is_some_and(|b| b == x || (b - x).abs() < min) {
            continue;
        }
        match last {
            Some(m)
                if r.t_us.saturating_sub(m.end) <= MOVE_GAP_US
                    && m.from.is_some_and(|f| (m.to > f) == (x > m.to)) =>
            {
                m.end = r.t_us;
                m.to = x;
                m.changes += 1;
            }
            _ => moves.push(Move { start: r.t_us, end: r.t_us, from: before, to: x, changes: 1 }),
        }
    }
    out
}

fn cmd_track(traces: &[Trace], script: Option<&str>, hook: &str, min: f64, top: usize) -> Result<(), String> {
    let tracks = tracks(traces, script, hook, min);
    let mut rows: Vec<_> =
        tracks.iter().flat_map(|((file, tag, name), v)| v.iter().map(move |m| (*file, m.start, *tag, name, m))).collect();
    if rows.is_empty() {
        return Err(format!("no call records with a number for hook '{hook}'"));
    }
    rows.sort_by_key(|r| (r.0, r.1));
    println!("{hook} — {} movements of {} values{}", rows.len(), tracks.len(), only(script));
    println!("{:>11} {:>10} {:>10} {:>10} {:>7}  value", "start", "duration", "from", "to", "changes");
    for (_, start, tag, name, m) in rows.iter().take(top) {
        let from = m.from.map_or("?".into(), fmt_num);
        println!(
            "{:>11} {:>10} {from:>10} {:>10} {:>7}  {} [{}]",
            fmt_us(*start), fmt_us(m.end - m.start), fmt_num(m.to), m.changes, name, tag.unwrap_or("-")
        );
    }
    if rows.len() > top {
        println!("… {} more (raise --top)", rows.len() - top);
    }
    Ok(())
}

/// One column of `series`: `HOOK[/ARG][:ret][:rate]`.
struct Column {
    label: String,
    hook: String,
    arg: Option<String>,
    ret: bool,
    rate: bool,
}

impl Column {
    fn parse(spec: &str) -> Result<Self, String> {
        let mut parts = spec.split(':');
        let name = parts.next().unwrap_or_default();
        let (hook, arg) = match name.split_once('/') {
            Some((h, a)) => (h, Some(a.to_string())),
            None => (name, None),
        };
        let mut c = Column { label: spec.into(), hook: hook.into(), arg, ret: false, rate: false };
        for p in parts {
            match p {
                "ret" => c.ret = true,
                "rate" => c.rate = true,
                _ => return Err(format!("{spec}: unknown column suffix ':{p}'")),
            }
        }
        Ok(c)
    }
}

/// Time (us) and value of every record a column matches. A return carries no
/// arguments, so it is matched to the innermost open call of the same hook and script.
fn samples(traces: &[Trace], script: Option<&str>, c: &Column) -> Vec<(u64, f64)> {
    let mut open: HashMap<Stream, Vec<bool>> = HashMap::new();
    let mut out = Vec::new();
    for (file, tag, r) in select(traces, script).filter(|(_, _, r)| r.name == c.hook) {
        let args = &r.args[tag.is_some() as usize..];
        let matches = match r.kind {
            Kind::Call => {
                let m = c.arg.as_ref().is_none_or(|a| args.iter().any(|v| matches!(v, Value::Str(s) if s == a)));
                open.entry((file, r.tid, tag)).or_default().push(m);
                m
            }
            Kind::Return => open.get_mut(&(file, r.tid, tag)).and_then(Vec::pop).unwrap_or(false),
        };
        if !matches || (r.kind == Kind::Return) != c.ret {
            continue;
        }
        let x = args.iter().rev().find_map(|a| match a {
            Value::Float(x) => Some(*x),
            Value::Int(x) => Some(*x as f64),
            _ => None,
        });
        out.extend(x.map(|x| (r.t_us, x)));
    }
    out
}

/// Bucket number -> last value in it, or its change per second since the last bucket's.
fn buckets(samples: &[(u64, f64)], every: f64, rate: bool) -> BTreeMap<u64, f64> {
    let mut last: BTreeMap<u64, (u64, f64)> = BTreeMap::new();
    for &(t, x) in samples {
        last.insert((t as f64 / 1e6 / every) as u64, (t, x));
    }
    if !rate {
        return last.into_iter().map(|(b, (_, x))| (b, x)).collect();
    }
    let v: Vec<_> = last.into_iter().collect();
    v.windows(2).map(|w| (w[1].0, (w[1].1.1 - w[0].1.1) / ((w[1].1.0 - w[0].1.0) as f64 / 1e6))).collect()
}

fn cmd_series(
    traces: &[Trace], script: Option<&str>, cols: &[Column], every: f64, from: f64, to: f64,
) -> Result<(), String> {
    if traces.len() > 1 {
        return Err("series reads one capture, not a directory".into());
    }
    let data: Vec<_> = cols.iter().map(|c| buckets(&samples(traces, script, c), every, c.rate)).collect();
    if let Some(i) = data.iter().position(BTreeMap::is_empty) {
        return Err(format!("no values for column '{}'", cols[i].label));
    }
    println!("last value in each {every} s{}", only(script));
    for (i, c) in cols.iter().enumerate() {
        println!("  [{}] {}", i + 1, c.label);
    }
    print!("{:>9}", "from (s)");
    (1..=cols.len()).for_each(|i| print!(" {:>12}", format!("[{i}]")));
    println!();
    let rows: BTreeSet<u64> = data.iter().flat_map(|d| d.keys().copied()).collect();
    for b in rows.into_iter().filter(|b| (from..to).contains(&(*b as f64 * every))) {
        print!("{:>9.2}", b as f64 * every);
        for d in &data {
            print!(" {:>12}", d.get(&b).map_or("-".into(), |x| format!("{x:.6}")));
        }
        println!();
    }
    Ok(())
}

fn demo_records() -> Vec<Record> {
    let mut v = Vec::new();
    let mut push = |t_us, kind, name: &str, args| {
        v.push(Record { t_us, tid: 1, kind, name: name.into(), args });
    };
    push(0, Kind::Call, "Initialise", vec![]);
    push(10, Kind::Return, "Initialise", vec![]);
    for i in 0..100u64 {
        let t = 1_000 + i * 16_667;
        push(t, Kind::Call, "Update", vec![Value::Float(0.016667)]);
        push(t + 5, Kind::Call, "GetSpeed", vec![]);
        push(t + 6, Kind::Return, "GetSpeed", vec![Value::Float(i as f64 * 0.1)]);
        if i % 10 == 0 {
            push(
                t + 8,
                Kind::Call,
                "SetControlValue",
                vec![Value::Str("Regulator".into()), Value::Int(0), Value::Float(i as f64 / 100.0)],
            );
        }
    }
    v
}

/// Two scripts updated in 100 ticks of phase 1, each followed by an empty tick of
/// phase 2. Every 10th tick, script 2 calls `Update` in script 1 (a nested call).
fn demo_records_tagged() -> Vec<Record> {
    const A: &str = "1:DemoEngine";
    const B: &str = "2:DemoWagon";
    let mut v = Vec::new();
    let mut push = |t_us, kind, name: &str, tag: &str, rest: Vec<Value>| {
        let mut args = vec![Value::Str(tag.into())];
        args.extend(rest);
        v.push(Record { t_us, tid: 1, kind, name: name.into(), args });
    };
    let ok = || vec![Value::Str("ok".into())];
    for (t, s) in [(0, A), (100, B)] {
        push(t, Kind::Call, "Initialise", s, vec![]);
        push(t + 10, Kind::Return, "Initialise", s, ok());
    }
    for i in 0..100u64 {
        let t = 1_000 + i * 20_000;
        let dt = || vec![Value::Float(0.02)];
        push(t, Kind::Call, "ScriptTick", NO_SCRIPT, vec![Value::Int(1)]);
        if i == 0 {
            push(t, Kind::Call, "Lookup", A, vec![Value::Str("Update".into()), Value::Bool(true)]);
        }
        push(t + 10, Kind::Call, "Update", A, dt());
        push(t + 20, Kind::Return, "Update", A, ok());
        push(t + 30, Kind::Call, "Update", B, dt());
        if i % 10 == 0 {
            push(t + 32, Kind::Call, "Update", A, dt());
            push(t + 34, Kind::Return, "Update", A, ok());
        }
        push(t + 40, Kind::Return, "Update", B, ok());
        push(t + 50, Kind::Return, "ScriptTick", NO_SCRIPT, ok());
        push(t + 60, Kind::Call, "ScriptTick", NO_SCRIPT, vec![Value::Int(2)]);
        push(t + 61, Kind::Return, "ScriptTick", NO_SCRIPT, ok());
    }
    v
}

fn cmd_demo(out: &Path, tagged: bool) -> Result<(), String> {
    let (flags, recs) =
        if tagged { (format::FLAG_SCRIPT_TAGS, demo_records_tagged()) } else { (0, demo_records()) };
    let mut buf = format::header(flags);
    for r in &recs {
        buf.extend(format::encode(r));
    }
    std::fs::write(out, buf).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote synthetic trace to {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_truncation() {
        let r = Record {
            t_us: 42,
            tid: 7,
            kind: Kind::Call,
            name: "SetControlValue".into(),
            args: vec![Value::Str("Reverser".into()), Value::Int(-1), Value::Float(0.5), Value::Bool(true), Value::Nil],
        };
        let mut b = format::header(0);
        b.extend(format::encode(&r));
        b.extend(format::encode(&r));
        let p = format::parse(&b).unwrap();
        assert_eq!(p.records.len(), 2);
        assert_eq!(p.records[0].args, r.args);
        assert!(p.stopped_at.is_none());

        b.truncate(b.len() - 3);
        let p = format::parse(&b).unwrap();
        assert_eq!(p.records.len(), 1);
        assert_eq!(p.stopped_at, Some(1));
        assert!(p.trailing_bytes > 0);
    }

    #[test]
    fn rejects_bad_magic() {
        assert!(format::parse(b"NOTATRACE...").is_err());
    }

    #[test]
    fn movements_split_on_direction_pause_and_name() {
        let rec = |ms: u64, name: &str, x: f64| Record {
            t_us: ms * 1000,
            tid: 1,
            kind: Kind::Call,
            name: "Set".into(),
            args: vec![Value::Str("1:A".into()), Value::Str(name.into()), Value::Float(0.0), Value::Float(x)],
        };
        let records = vec![
            rec(0, "T", 0.0),
            rec(10, "T", 0.1),
            rec(15, "R", 1.0),
            rec(20, "T", 0.2),
            rec(30, "T", 0.2), // repeats are not changes
            rec(40, "T", 0.1),
            rec(900, "T", 0.0), // same direction, after a pause
        ];
        let t = [Trace { tagged: true, records }];
        let all = tracks(&t, None, "Set", 0.0);
        assert_eq!(all.len(), 2);
        let got: Vec<_> =
            all[&(0, Some("1:A"), "T".into())].iter().map(|m| (m.start, m.end, m.from, m.to, m.changes)).collect();
        assert_eq!(
            got,
            [
                (0, 0, None, 0.0, 1),
                (10_000, 20_000, Some(0.0), 0.2, 2),
                (40_000, 40_000, Some(0.2), 0.1, 1),
                (900_000, 900_000, Some(0.1), 0.0, 1),
            ]
        );
        let coarse = tracks(&t, None, "Set", 0.15);
        let got: Vec<_> = coarse[&(0, Some("1:A"), "T".into())].iter().map(|m| m.to).collect();
        assert_eq!(got, [0.0, 0.2, 0.0]);
    }

    #[test]
    fn series_pairs_returns_with_call_arguments() {
        let rec = |ms: u64, kind, args: Vec<Value>| Record {
            t_us: ms * 1000,
            tid: 1,
            kind,
            name: "Get".into(),
            args: [vec![Value::Str("1:A".into())], args].concat(),
        };
        let mut records = Vec::new();
        for (ms, name, x) in [(0, "S", 1.0), (500, "R", 9.0), (900, "S", 2.0), (1900, "S", 5.0)] {
            records.push(rec(ms, Kind::Call, vec![Value::Str(name.into()), Value::Int(0)]));
            records.push(rec(ms, Kind::Return, vec![Value::Str("ok".into()), Value::Float(x)]));
        }
        let t = [Trace { tagged: true, records }];
        let got = samples(&t, None, &Column::parse("Get/S:ret").unwrap());
        assert_eq!(got, [(0, 1.0), (900_000, 2.0), (1_900_000, 5.0)]);
        assert_eq!(buckets(&got, 1.0, false), BTreeMap::from([(0, 2.0), (1, 5.0)]));
        assert_eq!(buckets(&got, 1.0, true), BTreeMap::from([(1, 3.0)]));
        assert!(Column::parse("Get:x").is_err());
    }

    fn tagged() -> Trace {
        Trace { tagged: true, records: demo_records_tagged() }
    }

    #[test]
    fn register_groups_by_object_and_script() {
        let reg = |tag: &str, object: &str, name: &str| Record {
            t_us: 0,
            tid: 1,
            kind: Kind::Call,
            name: "Register".into(),
            args: [tag, object, name].map(|s| Value::Str(s.into())).to_vec(),
        };
        let records = vec![
            reg("1:Sig", "Signal", "GetId"),
            reg("1:Sig", "Signal", "Set2DMapSignalState"),
            reg("2:Sig", "Signal", "GetId"),
            reg("3:Loco", "Engine", "GetSpeed"),
        ];
        let traces = [Trace { records, ..tagged() }];
        let got = offered(&traces, None);
        assert_eq!(got.len(), 2);
        assert_eq!(got["Signal"].names.len(), 2);
        assert_eq!(got["Signal"].scripts["Sig"].len(), 2);
        assert_eq!(got["Engine"].scripts.len(), 1);
    }

    #[test]
    fn header_flag_marks_tags() {
        assert!(!format::parse(&format::header(0)).unwrap().tagged);
        assert!(format::parse(&format::header(format::FLAG_SCRIPT_TAGS)).unwrap().tagged);
    }

    #[test]
    fn gaps_stay_within_script_and_capture() {
        // Script 2 runs once per 20 ms tick; mixing scripts would give 20 us gaps.
        let t = [tagged(), tagged()];
        let h = &summarise(&t, Some("2:DemoWagon"))["Update"];
        assert_eq!((h.calls, h.interval.n), (200, 198));
        assert_eq!((h.interval.min, h.interval.max), (20_000.0, 20_000.0));

        let all = &summarise(&t[..1], None)["Update"];
        assert_eq!(all.scripts.len(), 2);
        assert_eq!(all.interval.min, 22.0); // script 1: own update, then the nested call
    }

    #[test]
    fn untagged_string_arg_is_not_a_tag() {
        let t = [Trace { tagged: false, records: demo_records() }];
        assert!(select(&t, None).all(|(_, tag, _)| tag.is_none()));
        assert!(check_script(&t, "Regulator").is_err());
    }

    #[test]
    fn unknown_script_is_an_error() {
        let e = check_script(&[tagged()], "9:Nope").unwrap_err();
        assert!(e.contains("1:DemoEngine, 2:DemoWagon"), "{e}");
    }

    #[test]
    fn transitions_stay_within_script() {
        let t = [tagged()];
        assert!(!transitions(&t, None, None).contains_key(&("ScriptTick", "Update")));
    }

    #[test]
    fn tick_order_ignores_nested_calls_and_lookups() {
        let t = [tagged()];
        let s = tick_orders(&t);
        assert_eq!(s.phases["1"], (100, 100));
        assert_eq!(s.phases["2"], (100, 0));
        assert_eq!((s.lost_return, s.unfinished), (0, 0));
        let want = vec![("1:DemoEngine", "Update"), ("2:DemoWagon", "Update")];
        assert_eq!(s.orders.len(), 1);
        assert_eq!(s.orders[&(0, "1".to_string(), want)], (100, 1_000));
    }

    #[test]
    fn tick_order_survives_missing_returns() {
        // A Lua error jumps out of a call made by script 1: later scripts still count.
        let mut t = tagged();
        let i = t.records.iter().position(|r| r.name == "Update").unwrap();
        let mut inner = t.records[i].clone();
        inner.name = "SetControlValue".into();
        t.records.insert(i + 1, inner);
        assert_eq!(tick_orders(&[t]).orders.len(), 1);

        // The callback's own return is missing: reported. Last tick cut off: reported.
        let mut t = tagged();
        let i = t.records.iter().position(|r| r.name == "Update" && r.kind == Kind::Return).unwrap();
        t.records.remove(i);
        t.records.pop();
        let t = [t];
        let s = tick_orders(&t);
        assert_eq!((s.lost_return, s.unfinished), (1, 1));
    }
}
