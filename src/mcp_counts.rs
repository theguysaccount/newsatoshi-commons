//! Limits and private, daily MCP counts. No argument, credential or request logging.
use serde_json::Value;
use std::collections::{hash_map::RandomState, BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::hash::BuildHasher;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::Request;

const METHODS: [&str; 7] = [
    "initialize",
    "tools/list",
    "resources/list",
    "resources/read",
    "ping",
    "tools/call",
    "server/discover",
];
const COUNTS_FILE: &str = "mcp-counts-v1.json";
const MAX_FILE: u64 = 256 * 1024;
const MAX_SOURCES: usize = 4096;
type Counts = BTreeMap<u64, BTreeMap<String, [u64; 2]>>;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn tools() -> &'static HashSet<String> {
    static NAMES: OnceLock<HashSet<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        crate::agent::mcp_tools_list()["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
            .chain(["unknown_tool".into(), "__mcp_index_nonexistent__".into()])
            .collect()
    })
}

fn valid_label(key: &str) -> bool {
    if let Some(name) = key.strip_prefix("tools/call:") {
        return tools().contains(name);
    }
    METHODS.contains(&key) && key != "tools/call"
}

pub(crate) fn label(input: &Value) -> Option<String> {
    let method = input.get("method")?.as_str()?;
    if method == "tools/call" {
        let requested = input["params"]["name"].as_str().unwrap_or("");
        let tool = if tools().contains(requested) {
            requested
        } else {
            "unknown_tool"
        };
        return Some(format!("tools/call:{tool}"));
    }
    METHODS.contains(&method).then(|| method.to_owned())
}

#[derive(Default)]
struct Limit {
    minute: u64,
    salt: RandomState,
    sources: HashMap<u64, [u16; 2]>,
}
impl Limit {
    fn allow(&mut self, ip: Option<IpAddr>, tool: bool, minute: u64) -> bool {
        if self.minute != minute {
            self.minute = minute;
            self.sources.clear();
            self.salt = RandomState::new();
        }
        let key = self.salt.hash_one(ip);
        if self.sources.len() >= MAX_SOURCES && !self.sources.contains_key(&key) {
            return false;
        }
        let entry = self.sources.entry(key).or_default();
        let idx = usize::from(tool);
        entry[idx] = entry[idx].saturating_add(1);
        entry[idx] <= if tool { 30 } else { 120 }
    }
}

struct Daily {
    file: PathBuf,
    data: Counts,
}
impl Daily {
    fn open(file: PathBuf) -> Option<Self> {
        let mut data: Counts = match fs::symlink_metadata(&file) {
            Ok(m) if m.file_type().is_file() && m.len() <= MAX_FILE => {
                serde_json::from_slice(&fs::read(&file).ok()?).ok()?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            _ => return None,
        };
        if data.values().any(|row| {
            row.iter().any(|(key, [calls, errors])| {
                !valid_label(key) || errors > calls || *calls > 10_000_000
            })
        }) {
            return None;
        }
        let today = now() / 86400;
        data.retain(|d, _| *d <= today && today - *d < 30);
        Some(Self { file, data })
    }
    fn add(&mut self, day: u64, key: String, error: bool) {
        if !valid_label(&key) {
            return;
        }
        self.data.retain(|d, _| *d <= day && day - *d < 30);
        let n = self.data.entry(day).or_default().entry(key).or_default();
        if n[0] >= 10_000_000 {
            return;
        }
        n[0] += 1;
        n[1] += u64::from(error);
    }
    fn save(&self) -> std::io::Result<()> {
        let tmp = self.file.with_extension(format!(
            "tmp.{}.{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        let result = (|| {
            f.write_all(&serde_json::to_vec(&self.data)?)?;
            drop(f);
            fs::rename(&tmp, &self.file)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

pub(crate) struct Boundary {
    fly: bool,
    rate: Mutex<Limit>,
    daily: Option<Mutex<Daily>>,
}
impl Boundary {
    pub(crate) fn from_state_file(file: &Path) -> Self {
        let fly = std::env::var_os("FLY_APP_NAME").is_some();
        let enabled = std::env::var("COMMONS_MCP_COUNTS").as_deref() == Ok("1");
        let target = file.with_file_name(COUNTS_FILE);
        let daily = if enabled && target != file {
            Daily::open(target).map(Mutex::new)
        } else {
            None
        };
        Self {
            fly,
            rate: Mutex::default(),
            daily,
        }
    }
    pub(crate) fn allow(&self, req: &Request, tool: bool) -> bool {
        // Only trust the proxy header on Fly, never a client-supplied X-Forwarded-For.
        let peer = req.remote_addr().map(|a| a.ip());
        let source = if self.fly {
            req.headers()
                .iter()
                .rev()
                .find(|h| h.field.equiv("Fly-Client-IP"))
                .and_then(|h| h.value.as_str().trim().parse().ok())
                .or(peer)
        } else {
            peer
        };
        self.rate
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .allow(source, tool, now() / 60)
    }
    pub(crate) fn record(&self, req: &Request, key: Option<String>, body: Option<&Value>) {
        let (Some(mutex), Some(key)) = (&self.daily, key) else {
            return;
        };
        if req.headers().iter().any(|h| {
            (h.field.equiv("DNT") && h.value.as_str() == "1")
                || (h.field.equiv("User-Agent")
                    && h.value
                        .as_str()
                        .get(..10)
                        .is_some_and(|ua| ua.eq_ignore_ascii_case("rsio-probe")))
        }) {
            return;
        }
        let error = body.is_some_and(|b| {
            b.get("error").is_some() || b["result"]["isError"].as_bool() == Some(true)
        });
        let mut daily = mutex.lock().unwrap_or_else(|e| e.into_inner());
        daily.add(now() / 86400, key, error);
        // Observability must never prevent serving a response.
        let _ = daily.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn labels_and_totals_never_persist_supplied_fields() {
        let dir =
            std::env::temp_dir().join(format!("mcp-counters-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join(COUNTS_FILE);
        let mut c = Daily::open(file.clone()).unwrap();
        let day = now() / 86400;
        c.add(day - 30, "ping".into(), false);
        c.add(day - 29, "tools/list".into(), false);
        c.add(day, "tools/call:buyer-secret".into(), false);
        for name in [
            "buyer-secret",
            "newsatoshi_get_network_status",
            "private-value",
        ] {
            let key = label(&json!({"method":"tools/call","id":"buyer-secret",
                "params":{"name":name,"arguments":{"wallet":"private-value"}}}))
            .unwrap();
            c.add(day, key, name != "newsatoshi_get_network_status");
        }
        assert!(label(&json!({"method":"buyer-secret"})).is_none());
        c.save().unwrap();
        let bytes = fs::read_to_string(&file).unwrap();
        assert!(!bytes.contains("private") && !bytes.contains("buyer"));
        let mut back = Daily::open(file.clone()).unwrap();
        assert_eq!(back.data.len(), 2);
        assert_eq!(back.data[&day]["tools/call:unknown_tool"], [2, 2]);
        assert_eq!(
            back.data[&day]["tools/call:newsatoshi_get_network_status"],
            [1, 0]
        );
        back.add(day, "tools/list".into(), false);
        back.save().unwrap();
        assert_eq!(
            Daily::open(file.clone()).unwrap().data[&day]["tools/list"],
            [1, 0]
        );
        fs::write(&file, "{\"0\":{\"buyer-secret\":[1,0]}}").unwrap();
        assert!(Daily::open(file.clone()).is_none());
        fs::write(&file, "{\"0\":{\"ping\":[0,2]}}").unwrap();
        assert!(Daily::open(file).is_none());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn limits_are_separate_bounded_and_reset_each_minute() {
        let mut g = Limit::default();
        let first = Some("192.0.2.1".parse().unwrap());
        let second = Some("192.0.2.2".parse().unwrap());
        for i in 0..120 {
            assert!(g.allow(first, false, 1));
            assert_eq!(g.allow(first, true, 1), i < 30);
        }
        assert!(!g.allow(first, false, 1));
        assert!(g.allow(second, false, 1));
        assert!(g.allow(first, false, 2) && g.allow(first, true, 2));
        for n in 0..5000u32 {
            g.allow(Some(std::net::Ipv4Addr::from(n).into()), false, 2);
        }
        assert_eq!(g.sources.len(), MAX_SOURCES);
        assert!(!g.allow(second, false, 2));
        assert!(g.allow(second, true, 3));
        assert_eq!(g.sources.len(), 1);
    }
}
