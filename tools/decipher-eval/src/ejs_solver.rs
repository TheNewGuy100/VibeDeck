//! Runs the yt-dlp-ejs solver bundles inside a fresh QuickJS runtime. The engine has no network,
//! file, process or module bindings. Debug/lab use only: the limits are far above the app
//! executor's on purpose, and one solve takes about a minute on a full player.
//!
//! Solver logic: yt-dlp/ejs (Unlicense) bundling meriyah (ISC) and astring (MIT).
//! Errors are fixed or single-line sanitized codes; player source is never echoed.
use rquickjs::{Context, Function, Runtime, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::{Duration, Instant};

const MEMORY_LIMIT: usize = 1024 * 1024 * 1024;
const STACK_LIMIT: usize = 256 * 1024 * 1024;
const THREAD_STACK: usize = 512 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(300);
const BUNDLE_LIMIT: u64 = 1024 * 1024;

pub fn clean(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(160)
        .collect()
}

fn exception_text(ctx: &rquickjs::Ctx<'_>) -> String {
    let value = ctx.catch();
    if let Some(s) = value.as_string() {
        return clean(&s.to_string().unwrap_or_default());
    }
    if let Some(o) = value.as_object() {
        if let Ok(message) = o.get::<_, String>("message") {
            return clean(&message);
        }
    }
    "non_string_exception".to_string()
}

pub fn read_bundle(dir: &std::path::Path, name: &str) -> Result<String, String> {
    let path = dir.join(name);
    let meta = std::fs::metadata(&path).map_err(|_| format!("{name}_missing"))?;
    if meta.len() > BUNDLE_LIMIT {
        return Err(format!("{name}_too_large"));
    }
    std::fs::read_to_string(&path).map_err(|_| format!("{name}_unreadable"))
}

/// Tab-separated lines: `OK\t<in>\t<out>` per challenge, or one `ERR\t<message>`.
pub fn run_solver(
    lib: &str,
    core: &str,
    player: &str,
    challenge_list: &[String],
) -> Result<String, String> {
    let runtime = Runtime::new().map_err(|_| "runtime_setup".to_string())?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    runtime.set_max_stack_size(STACK_LIMIT);
    let expired = Arc::new(AtomicBool::new(false));
    let flag = expired.clone();
    let deadline = Instant::now() + DEADLINE;
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let stop = Instant::now() >= deadline;
        if stop {
            flag.store(true, Ordering::Relaxed);
        }
        stop
    })));
    let context = Context::full(&runtime).map_err(|_| "context_setup".to_string())?;
    // Callers validate every entry to plain [A-Za-z0-9_-], so no escaping is needed.
    let challenges = format!(
        "[{}]",
        challenge_list
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(",")
    );
    let out = context.with(|ctx| -> Result<String, String> {
        for (what, source) in [("lib", lib), ("globals", "Object.assign(globalThis, lib);"), ("core", core)] {
            if ctx.eval::<Value, _>(source).is_err() {
                return Err(format!("{what}_failed: {}", exception_text(&ctx)));
            }
        }
        let harness: Function = ctx
            .eval(
                "(function(player, challenges){\
                   const r = jsc({type:'player', player:player, requests:[{type:'n', challenges:JSON.parse(challenges)}], output_preprocessed:false});\
                   const resp = r.responses[0];\
                   if (resp.type !== 'result') return 'ERR\\t' + String(resp.error).split('\\n')[0];\
                   return Object.entries(resp.data).map(([k, v]) => 'OK\\t' + k + '\\t' + v).join('\\n');\
                 })",
            )
            .map_err(|_| format!("harness_failed: {}", exception_text(&ctx)))?;
        match harness.call::<_, String>((player, challenges.as_str())) {
            Ok(text) => Ok(text),
            Err(_) => Err(format!("solver_threw: {}", exception_text(&ctx))),
        }
    });
    if expired.load(Ordering::Relaxed) {
        return Err("deadline_exceeded".to_string());
    }
    out
}

/// Same as `run_solver` on a thread with a stack big enough for the solver's recursion.
pub fn run_solver_threaded(
    lib: String,
    core: String,
    player: String,
    challenges: Vec<String>,
) -> Result<String, String> {
    std::thread::Builder::new()
        .stack_size(THREAD_STACK)
        .spawn(move || run_solver(&lib, &core, &player, &challenges))
        .map_err(|_| "solver_thread_spawn_failed".to_string())?
        .join()
        .unwrap_or_else(|_| Err("solver_thread_panicked".to_string()))
}

/// Solves one `n` challenge from the solver directory and the player source. Returns only the
/// transformed value; every failure is a short code.
pub fn solve_one(
    solver_dir: &std::path::Path,
    player: &str,
    challenge: &str,
) -> Result<String, String> {
    let plain = |s: &str| {
        (8..=64).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    if !plain(challenge) {
        return Err("invalid_challenge".to_string());
    }
    let lib = read_bundle(solver_dir, "lib.min.js")?;
    let core = read_bundle(solver_dir, "core.min.js")?;
    let text = run_solver_threaded(lib, core, player.to_string(), vec![challenge.to_string()])?;
    if let Some(error) = text.strip_prefix("ERR\t") {
        return Err(format!("solver_error: {}", clean(error)));
    }
    let output = text
        .lines()
        .find_map(|line| {
            let mut parts = line.splitn(3, '\t');
            match (parts.next(), parts.next(), parts.next()) {
                (Some("OK"), Some(input), Some(output)) if input == challenge => Some(output),
                _ => None,
            }
        })
        .ok_or_else(|| "solver_no_output".to_string())?;
    if output.is_empty()
        || output.len() > 128
        || !output
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("solver_output_rejected".to_string());
    }
    Ok(output.to_string())
}

// ---- two-stage use: prepare a player once per revision, then answer challenges quickly ----

/// Challenge text accepted for `n` and `sig`: URL-safe characters only, so it can sit inside a
/// JS string literal without escaping.
fn challenge_ok(s: &str) -> bool {
    (1..=512).contains(&s.len())
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'%' | b'=' | b'.' | b'~' | b'+' | b'/')
        })
}

/// A unit of work for the persistent solver thread. It receives the context and the flag the
/// interrupt handler raises when the deadline passes.
type SolverJob = Box<dyn FnOnce(&rquickjs::Ctx<'_>, &AtomicBool) + Send>;

struct Warm {
    dir: std::path::PathBuf,
    jobs: mpsc::Sender<SolverJob>,
}

/// One solver thread for the whole process: the runtime and the solver bundles are set up once
/// instead of on every call (the setup, the thread and two file reads were most of a solve).
static WARM: Mutex<Option<Warm>> = Mutex::new(None);

fn warm_loop(lib: String, core: String, jobs: mpsc::Receiver<SolverJob>, ready: mpsc::Sender<Result<(), String>>) {
    type Parts = (Runtime, Context, Arc<AtomicBool>, Arc<Mutex<Instant>>);
    let setup = || -> Result<Parts, String> {
        let runtime = Runtime::new().map_err(|_| "runtime_setup".to_string())?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(STACK_LIMIT);
        let expired = Arc::new(AtomicBool::new(false));
        let flag = expired.clone();
        let deadline = Arc::new(Mutex::new(Instant::now() + DEADLINE));
        let limit = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let stop = limit.lock().map_or(true, |at| Instant::now() >= *at);
            if stop {
                flag.store(true, Ordering::Relaxed);
            }
            stop
        })));
        let context = Context::full(&runtime).map_err(|_| "context_setup".to_string())?;
        context.with(|ctx| -> Result<(), String> {
            for (what, source) in [("lib", lib.as_str()), ("globals", "Object.assign(globalThis, lib);"), ("core", core.as_str())] {
                if ctx.eval::<Value, _>(source).is_err() {
                    return Err(format!("{what}_failed: {}", exception_text(&ctx)));
                }
            }
            Ok(())
        })?;
        Ok((runtime, context, expired, deadline))
    };
    let (runtime, context, expired, deadline) = match setup() {
        Ok(parts) => {
            let _ = ready.send(Ok(()));
            parts
        }
        Err(code) => {
            let _ = ready.send(Err(code));
            return;
        }
    };
    while let Ok(job) = jobs.recv() {
        if let Ok(mut at) = deadline.lock() {
            *at = Instant::now() + DEADLINE;
        }
        expired.store(false, Ordering::Relaxed);
        context.with(|ctx| job(&ctx, &expired));
        // A runtime that hit its deadline is not trusted again: the next call starts a new one.
        if expired.load(Ordering::Relaxed) {
            break;
        }
    }
    drop(context);
    drop(runtime);
}

fn spawn_warm(dir: &std::path::Path) -> Result<Warm, String> {
    let lib = read_bundle(dir, "lib.min.js")?;
    let core = read_bundle(dir, "core.min.js")?;
    let (jobs, queue) = mpsc::channel::<SolverJob>();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .stack_size(THREAD_STACK)
        .spawn(move || warm_loop(lib, core, queue, ready_tx))
        .map_err(|_| "solver_thread_spawn_failed".to_string())?;
    ready_rx.recv().map_err(|_| "solver_thread_panicked".to_string())??;
    Ok(Warm { dir: dir.to_path_buf(), jobs })
}

/// Hands a job to the persistent thread, starting a new one if there is none, it serves another
/// directory, or it is gone (a deadline or a panic ended it).
fn submit(dir: &std::path::Path, job: SolverJob) -> Result<(), String> {
    let mut slot = WARM.lock().map_err(|_| "solver_state_poisoned".to_string())?;
    let mut job = Some(job);
    for _ in 0..2 {
        if slot.as_ref().is_none_or(|warm| warm.dir != dir) {
            *slot = Some(spawn_warm(dir)?);
        }
        let Some(warm) = slot.as_ref() else { break };
        match warm.jobs.send(job.take().ok_or("solver_job_lost")?) {
            Ok(()) => return Ok(()),
            Err(mpsc::SendError(returned)) => {
                *slot = None;
                job = Some(returned);
            }
        }
    }
    Err("solver_thread_unavailable".to_string())
}

fn with_solver<T: Send + 'static>(
    solver_dir: &std::path::Path,
    job: impl FnOnce(&rquickjs::Ctx<'_>) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (result_tx, result_rx) = mpsc::channel::<Result<T, String>>();
    submit(
        solver_dir,
        Box::new(move |ctx, expired| {
            let out = job(ctx);
            let out = if expired.load(Ordering::Relaxed) { Err("deadline_exceeded".to_string()) } else { out };
            let _ = result_tx.send(out);
        }),
    )?;
    result_rx.recv().unwrap_or_else(|_| Err("solver_thread_panicked".to_string()))
}

/// Starts the persistent solver thread (and loads the bundles) ahead of the first solve.
pub fn warm(solver_dir: &std::path::Path) -> Result<(), String> {
    with_solver(solver_dir, |ctx| {
        ctx.eval::<i32, _>("0").map(|_| ()).map_err(|_| "warm_failed".to_string())
    })
}

/// Parses and rewrites a player once (about a minute in a debug build). The returned script is
/// what `solve_prepared` needs; it depends only on the player revision and can be cached.
pub fn prepare_player(solver_dir: &std::path::Path, player: &str) -> Result<String, String> {
    let player = player.to_string();
    with_solver(solver_dir, move |ctx| {
        let harness: Function = ctx
            .eval("(function(p){const r=jsc({type:'player',player:p,requests:[],output_preprocessed:true});return r.preprocessed_player;})")
            .map_err(|_| format!("harness_failed: {}", exception_text(ctx)))?;
        harness
            .call::<_, String>((player.as_str(),))
            .map_err(|_| format!("prepare_threw: {}", exception_text(ctx)))
    })
}

/// Answers from a prepared script. Returns `(n answers, sig answers)` as `(input, output)` pairs.
#[allow(clippy::type_complexity)]
pub fn solve_prepared(
    solver_dir: &std::path::Path,
    prepared: &str,
    n_challenges: &[String],
    sig_challenges: &[String],
) -> Result<(Vec<(String, String)>, Vec<(String, String)>), String> {
    if n_challenges.is_empty() && sig_challenges.is_empty() {
        return Ok((vec![], vec![]));
    }
    if !n_challenges.iter().chain(sig_challenges).all(|c| challenge_ok(c)) {
        return Err("invalid_challenge".to_string());
    }
    let list = |v: &[String]| format!("[{}]", v.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(","));
    let (ns, sigs) = (list(n_challenges), list(sig_challenges));
    let prepared = prepared.to_string();
    let text = with_solver(solver_dir, move |ctx| {
        let harness: Function = ctx
            .eval(
                "(function(pp, ns, sigs){\
                   const reqs=[]; const kinds=[];\
                   const n=JSON.parse(ns), s=JSON.parse(sigs);\
                   if(n.length){reqs.push({type:'n',challenges:n});kinds.push('n');}\
                   if(s.length){reqs.push({type:'sig',challenges:s});kinds.push('sig');}\
                   const r=jsc({type:'preprocessed',preprocessed_player:pp,requests:reqs});\
                   const lines=[];\
                   r.responses.forEach((resp,i)=>{\
                     if(resp.type!=='result'){lines.push('ERR\\t'+kinds[i]+'\\t'+String(resp.error).split('\\n')[0]);return;}\
                     for(const [k,v] of Object.entries(resp.data)) lines.push('OK\\t'+kinds[i]+'\\t'+k+'\\t'+v);\
                   });\
                   return lines.join('\\n');\
                 })",
            )
            .map_err(|_| format!("harness_failed: {}", exception_text(ctx)))?;
        harness
            .call::<_, String>((prepared.as_str(), ns.as_str(), sigs.as_str()))
            .map_err(|_| format!("solver_threw: {}", exception_text(ctx)))
    })?;
    parse_answers(&text)
}

type Answers = (Vec<(String, String)>, Vec<(String, String)>);

/// Parses the harness lines: `OK\t<kind>\t<in>\t<out>` per challenge or `ERR\t<kind>\t<message>`.
fn parse_answers(text: &str) -> Result<Answers, String> {
    let (mut n_out, mut sig_out) = (vec![], vec![]);
    for line in text.lines() {
        let parts: Vec<&str> = line.splitn(4, '\t').collect();
        match parts.as_slice() {
            ["ERR", kind, message] => return Err(format!("solver_error_{kind}: {}", clean(message))),
            ["OK", kind, input, output] => {
                if output.is_empty() || output.len() > 512 || !challenge_ok(output) {
                    return Err("solver_output_rejected".to_string());
                }
                let pair = ((*input).to_string(), (*output).to_string());
                if *kind == "n" { n_out.push(pair) } else { sig_out.push(pair) }
            }
            _ => {}
        }
    }
    Ok((n_out, sig_out))
}

/// Answers challenges from a player that is evaluated once per revision and kept. The bundle's own
/// `preprocessed` request compiles and runs the whole player on every call (about half a second)
/// only to get the `n` and `sig` functions; here those functions are cached by `key` (the revision)
/// and each challenge is a plain call. Returns `MISS` when `key` is not cached and no player was given.
const CACHED_HARNESS: &str = "(function(key, pp, ns, sigs){\
  const cache = (globalThis.__vdSolvers = globalThis.__vdSolvers || new Map());\
  let solvers = cache.get(key);\
  if (!solvers) {\
    if (!pp) return 'MISS';\
    solvers = (function(e){ const out = {n: null, sig: null}; Function('_result', e)(out); return out; })(pp);\
    cache.set(key, solvers);\
    while (cache.size > 2) cache.delete(cache.keys().next().value);\
  }\
  const lines = [];\
  for (const [kind, list] of [['n', JSON.parse(ns)], ['sig', JSON.parse(sigs)]]) {\
    if (!list.length) continue;\
    const fn = solvers[kind];\
    if (!fn) { lines.push('ERR\\t' + kind + '\\tFailed to extract ' + kind + ' function'); continue; }\
    try { for (const c of list) lines.push('OK\\t' + kind + '\\t' + c + '\\t' + fn(c)); }\
    catch (e) { lines.push('ERR\\t' + kind + '\\t' + String((e && e.message) || e).split('\\n')[0]); }\
  }\
  return lines.join('\\n');\
})";

fn cache_key_ok(key: &str) -> bool {
    (1..=256).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
}

fn run_cached(solver_dir: &std::path::Path, key: &str, prepared: &str, ns: &str, sigs: &str) -> Result<String, String> {
    let (key, prepared, ns, sigs) = (key.to_string(), prepared.to_string(), ns.to_string(), sigs.to_string());
    with_solver(solver_dir, move |ctx| {
        let harness: Function = ctx
            .eval(CACHED_HARNESS)
            .map_err(|_| format!("harness_failed: {}", exception_text(ctx)))?;
        harness
            .call::<_, String>((key.as_str(), prepared.as_str(), ns.as_str(), sigs.as_str()))
            .map_err(|_| format!("solver_threw: {}", exception_text(ctx)))
    })
}

/// Evaluates the prepared player now and keeps it under `key`, so the first challenge does not wait.
pub fn prime(solver_dir: &std::path::Path, key: &str, prepared: &str) -> Result<(), String> {
    if !cache_key_ok(key) {
        return Err("invalid_cache_key".to_string());
    }
    run_cached(solver_dir, key, prepared, "[]", "[]").map(|_| ())
}

/// Same answers as `solve_prepared`, but the player is evaluated once per `key` and reused. The
/// prepared text is only handed over when the key is not cached yet.
pub fn solve_cached(
    solver_dir: &std::path::Path,
    key: &str,
    prepared: &str,
    n_challenges: &[String],
    sig_challenges: &[String],
) -> Result<Answers, String> {
    if n_challenges.is_empty() && sig_challenges.is_empty() {
        return Ok((vec![], vec![]));
    }
    if !cache_key_ok(key) {
        return Err("invalid_cache_key".to_string());
    }
    if !n_challenges.iter().chain(sig_challenges).all(|c| challenge_ok(c)) {
        return Err("invalid_challenge".to_string());
    }
    let list = |v: &[String]| format!("[{}]", v.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(","));
    let (ns, sigs) = (list(n_challenges), list(sig_challenges));
    let mut text = run_cached(solver_dir, key, "", &ns, &sigs)?;
    if text == "MISS" {
        text = run_cached(solver_dir, key, prepared, &ns, &sigs)?;
    }
    parse_answers(&text)
}

#[cfg(test)]
mod prepared_tests {
    use super::*;

    #[test]
    fn challenge_filter_rejects_quotes_backslashes_and_control_characters() {
        assert!(challenge_ok("aB3-_%3D=.~+/"));
        for bad in ["", "a\"b", "a\\b", "a b", "a\nb", "a;b", "é"] {
            assert!(!challenge_ok(bad), "{bad:?}");
        }
        assert!(!challenge_ok(&"a".repeat(513)));
    }

    /// Real solver + tiny synthetic player (n only): the two-stage path must answer n and report
    /// a missing sig function as an error code, not as a harness failure. Skipped without the solver.
    #[test]
    fn prepared_two_stage_answers_n_on_a_synthetic_player() {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
        let dir = std::path::PathBuf::from(local).join("VibeDeck").join("ejs-solver");
        if !dir.join("core.min.js").exists() {
            return;
        }
        let player = "var _yt_player={};(function(g){var window=this;var U=class{constructor(a){this.a=a;this.q={}}set(k,v){this.q[k]=v}get(k){return this.q[k]||null}mat(){if(this.q.n){var e=this.q.n.split(\"\");e.reverse();e.splice(0,2);this.q.n=e.join(\"\")}}};var F=function(a,b=\"\",c=\"\"){a=new U(a);a.set(\"alr\",\"yes\");return a};g.F=F;})(_yt_player);";
        let prepared = prepare_player(&dir, player).unwrap();
        let (n, sig) = solve_prepared(&dir, &prepared, &["abcdefgh12345678".to_string()], &[]).unwrap();
        // The synthetic player reverses `n` and drops two characters.
        assert_eq!(n, vec![("abcdefgh12345678".to_string(), "654321hgfedcba".to_string())]);
        assert!(sig.is_empty());
    }

    /// Real solver: successive solves share one persistent thread, and a second prepare + solve in the
    /// same runtime still answers correctly. Skipped without the solver bundles.
    #[test]
    fn the_persistent_solver_answers_repeated_jobs() {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
        let dir = std::path::PathBuf::from(local).join("VibeDeck").join("ejs-solver");
        if !dir.join("core.min.js").exists() {
            return;
        }
        warm(&dir).unwrap();
        let player = "var _yt_player={};(function(g){var window=this;var U=class{constructor(a){this.a=a;this.q={}}set(k,v){this.q[k]=v}get(k){return this.q[k]||null}mat(){if(this.q.n){var e=this.q.n.split(\"\");e.reverse();e.splice(0,2);this.q.n=e.join(\"\")}}};var F=function(a,b=\"\",c=\"\"){a=new U(a);a.set(\"alr\",\"yes\");return a};g.F=F;})(_yt_player);";
        let prepared = prepare_player(&dir, player).unwrap();
        for input in ["abcdefgh12345678", "zyxwvuts87654321", "abcdefgh12345678"] {
            let (n, _) = solve_prepared(&dir, &prepared, &[input.to_string()], &[]).unwrap();
            let expected: String = input.chars().rev().skip(2).collect();
            assert_eq!(n, vec![(input.to_string(), expected)]);
        }
    }

    /// Real solver: the player is evaluated once per key, later calls need no prepared text, a
    /// second key is independent, and errors keep their shape. Skipped without the solver bundles.
    #[test]
    fn cached_solving_reuses_the_evaluated_player() {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
        let dir = std::path::PathBuf::from(local).join("VibeDeck").join("ejs-solver");
        if !dir.join("core.min.js").exists() {
            return;
        }
        let player = "var _yt_player={};(function(g){var window=this;var U=class{constructor(a){this.a=a;this.q={}}set(k,v){this.q[k]=v}get(k){return this.q[k]||null}mat(){if(this.q.n){var e=this.q.n.split(\"\");e.reverse();e.splice(0,2);this.q.n=e.join(\"\")}}};var F=function(a,b=\"\",c=\"\"){a=new U(a);a.set(\"alr\",\"yes\");return a};g.F=F;})(_yt_player);";
        let prepared = prepare_player(&dir, player).unwrap();
        let ask = |key: &str, text: &str, input: &str| solve_cached(&dir, key, text, &[input.to_string()], &[]);
        // First call carries the player; later calls for the same key carry nothing.
        let (n, _) = ask("/s/player/test-a/base.js", &prepared, "abcdefgh12345678").unwrap();
        assert_eq!(n, vec![("abcdefgh12345678".to_string(), "654321hgfedcba".to_string())]);
        let (n, _) = ask("/s/player/test-a/base.js", "", "zyxwvuts87654321").unwrap();
        let expected: String = "zyxwvuts87654321".chars().rev().skip(2).collect();
        assert_eq!(n, vec![("zyxwvuts87654321".to_string(), expected)]);
        // An unknown key without a player is a miss that is then served by the second attempt's text.
        let (n, _) = ask("/s/player/test-b/base.js", &prepared, "abcdefgh12345678").unwrap();
        assert_eq!(n.len(), 1);
        // The synthetic player never touches `s`, so sig answers `null`, exactly as the uncached path does.
        let (n, sig) = solve_cached(&dir, "/s/player/test-a/base.js", "", &[], &["abcdefgh12345678".to_string()]).unwrap();
        assert!(n.is_empty());
        assert_eq!(sig, vec![("abcdefgh12345678".to_string(), "null".to_string())]);
        let (_, uncached) = solve_prepared(&dir, &prepared, &[], &["abcdefgh12345678".to_string()]).unwrap();
        assert_eq!(sig, uncached, "cached and uncached answers agree");
        prime(&dir, "/s/player/test-c/base.js", &prepared).unwrap();
        assert!(ask("/s/player/test-c/base.js", "", "abcdefgh12345678").is_ok());
    }

    /// Lab timing on the newest prepared player in the local cache (a public script, no secrets):
    /// the bundle's own request against the cached player. Run with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_player_timing() {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
        let root = std::path::PathBuf::from(local).join("VibeDeck");
        let dir = root.join("ejs-solver");
        let Some(file) = std::fs::read_dir(root.join("player-prepared")).ok().and_then(|read| {
            read.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "js")).max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        }) else { return };
        let prepared = std::fs::read_to_string(file.path()).unwrap();
        let challenge = vec!["Y7fQe1bZk0aT9cD_m4XuLwPqRs2".to_string()];
        let time = |label: &str, run: &dyn Fn() -> Result<Answers, String>| {
            let started = Instant::now();
            let outcome = run();
            println!("{label}: {} ms ({})", started.elapsed().as_millis(), if outcome.is_ok() { "ok" } else { "error" });
        };
        println!("prepared player: {} bytes", prepared.len());
        warm(&dir).unwrap();
        time("uncached #1", &|| solve_prepared(&dir, &prepared, &challenge, &[]));
        time("uncached #2", &|| solve_prepared(&dir, &prepared, &challenge, &[]));
        time("cached   #1 (evaluates the player)", &|| solve_cached(&dir, "lab/real", &prepared, &challenge, &[]));
        for round in 2..=5 {
            time(&format!("cached   #{round}"), &|| solve_cached(&dir, "lab/real", &prepared, &challenge, &[]));
        }
    }

    #[test]
    fn cached_solving_validates_before_touching_the_solver() {
        let dir = std::path::Path::new("definitely-missing-dir");
        assert_eq!(solve_cached(dir, "key", "", &[], &[]), Ok((vec![], vec![])));
        assert_eq!(solve_cached(dir, "bad key", "", &["abcdefgh".to_string()], &[]), Err("invalid_cache_key".to_string()));
        assert_eq!(solve_cached(dir, "key", "", &["a\"b".to_string()], &[]), Err("invalid_challenge".to_string()));
        assert_eq!(prime(dir, "", ""), Err("invalid_cache_key".to_string()));
    }

    #[test]
    fn solve_with_no_challenges_needs_no_solver() {
        let dir = std::path::Path::new("definitely-missing-dir");
        assert_eq!(solve_prepared(dir, "", &[], &[]), Ok((vec![], vec![])));
    }

    #[test]
    fn solve_refuses_bad_challenges_before_touching_the_solver() {
        let dir = std::path::Path::new("definitely-missing-dir");
        assert_eq!(solve_prepared(dir, "", &["a\"b".to_string()], &[]), Err("invalid_challenge".to_string()));
    }
}
