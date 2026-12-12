//! The bridge's authoritative Snowball ledger on its identity sled.
//!
//! Every bridge event and mutation (`LedgerRecord`, the same keccak-chained
//! bytes the retired Cozo `bridge-core` session held) is appended here as one
//! JSON line and `fsync`ed before the append returns, so nothing is
//! acknowledged before it is durable on the sled.
//!
//! Layout (root = `<sled>/snowball/bridge-ledger`, mode 0700, host-only):
//!
//! ```text
//! chain/open.jsonl                          open segment (the tail)
//! chain/sealed/<first:020>-<last:020>.jsonl segments closed at a checkpoint
//! checkpoint.json                           header line + derived-state bytes
//! ```
//!
//! A checkpoint is written at each vectorization point (`finalize_session`)
//! and every `OP_BRIDGE_LEDGER_CHECKPOINT_EVERY` records. It names the last
//! event id and chain head hash, and carries a blake3 digest of the derived
//! state bytes it stores. The open segment is sealed in the same step.
//! Startup loads that checkpoint. It does not replay the ledger. The ledger
//! is an append-only log on the identity sled, not a subvolume.
//!
//! Sealed segments stay on the sled as history unless
//! `OP_BRIDGE_LEDGER_PRUNE_SEALED=1`, which removes every segment older than
//! the newest checkpoint boundary.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const CHAIN: &str = "chain";
const CURRENT: &str = "open.jsonl";
const SEALED: &str = "sealed";
const CHECKPOINT: &str = "checkpoint.json";
const CHECKPOINT_TMP: &str = "checkpoint.json.tmp";
pub(crate) const CHECKPOINT_VERSION: u32 = 1;
const DEFAULT_CHECKPOINT_EVERY: u64 = 4096;

/// Records between automatic checkpoints (0 disables the count trigger).
pub(crate) fn checkpoint_every() -> u64 {
    std::env::var("OP_BRIDGE_LEDGER_CHECKPOINT_EVERY")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(DEFAULT_CHECKPOINT_EVERY)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckpointHeader {
    pub version: u32,
    /// Last event folded into the checkpoint. Startup does not replay after it.
    pub last_event_id: u64,
    /// `event_hash` of that event: the first tail record must link to it.
    pub head_hash: String,
    /// blake3 (hex) of the state bytes that follow the header line.
    pub state_digest: String,
    pub state_bytes: u64,
    /// The sealed segment whose final record is `last_event_id`, if any.
    pub sealed_segment: Option<String>,
    pub created_at: String,
}

pub(crate) struct Checkpoint {
    pub header: CheckpointHeader,
    pub state: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Segment {
    path: PathBuf,
    first: u64,
    last: u64,
}

struct State {
    root: PathBuf,
    current: File,
    /// Byte length of the durable, newline-terminated current segment.
    current_len: u64,
    /// event id -> (offset, length without newline) within open.jsonl.
    offsets: BTreeMap<u64, (u64, u64)>,
    checkpoint: Option<CheckpointHeader>,
    since_checkpoint: u64,
    /// Exclusive owner. Released when the last ledger handle is dropped.
    owner_lock: File,
}

/// Cheap to clone; one owner (the bridge's `PersistentCore`) appends.
#[derive(Clone)]
pub(crate) struct SnowballLedger {
    state: Arc<Mutex<State>>,
}

fn create_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new().mode(0o700).recursive(true).create(path)
        .with_context(|| format!("create {}", path.display()))
}

fn sync_dir(path: &Path) -> Result<()> {
    File::open(path)?.sync_all().with_context(|| format!("sync {}", path.display()))
}

fn segment_name(first: u64, last: u64) -> String {
    format!("{first:020}-{last:020}.jsonl")
}

fn last_line_tip(path: &Path, len: u64) -> Result<(u64, String)> {
    ensure!(len > 0, "bridge ledger tail is empty");
    let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut pos = len - 1;
    let mut byte = [0_u8; 1];
    while pos > 0 {
        pos -= 1;
        file.read_exact_at(&mut byte, pos)?;
        if byte[0] == b'\n' {
            pos += 1;
            break;
        }
        ensure!(len - pos <= 1024 * 1024, "bridge ledger tail line exceeds 1 MiB");
    }
    let body_len = (len - 1 - pos) as usize;
    let mut bytes = vec![0_u8; body_len];
    if body_len > 0 {
        file.read_exact_at(&mut bytes, pos)?;
    }
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).context("bridge ledger tail is not JSON")?;
    let event_id = value
        .pointer("/record/event/event_id")
        .and_then(|id| id.as_u64())
        .context("bridge ledger tail has no event id")?;
    let event_hash = value
        .pointer("/record/event/event_hash")
        .and_then(|hash| hash.as_str())
        .context("bridge ledger tail has no event hash")?
        .to_owned();
    ensure!(!event_hash.is_empty(), "bridge ledger tail event hash is empty");
    Ok((event_id, event_hash))
}

fn parse_segment(path: PathBuf) -> Option<Segment> {
    let name = path.file_name()?.to_str()?;
    let (first, last) = name.strip_suffix(".jsonl")?.split_once('-')?;
    let (first, last) = (first.parse().ok()?, last.parse().ok()?);
    (first >= 1 && last >= first).then_some(Segment { path, first, last })
}

fn read_checkpoint(path: &Path) -> Result<Option<Checkpoint>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("read bridge ledger checkpoint"),
    };
    let split = bytes.iter().position(|byte| *byte == b'\n').context("bridge ledger checkpoint header unterminated")?;
    let header: CheckpointHeader = serde_json::from_slice(&bytes[..split]).context("decode bridge ledger checkpoint header")?;
    let state = bytes[split + 1..].to_vec();
    ensure!(header.version == CHECKPOINT_VERSION, "bridge ledger checkpoint version unsupported");
    ensure!(state.len() as u64 == header.state_bytes
        && blake3::hash(&state).to_hex().as_str() == header.state_digest,
        "bridge ledger checkpoint state digest invalid");
    Ok(Some(Checkpoint { header, state }))
}

impl SnowballLedger {
    /// Open (creating) the ledger. A final line without its newline was never
    /// acknowledged (the append fsyncs the newline with the record), so it is
    /// cut off loudly. A checkpoint is returned unverified against the chain.
    /// A damaged checkpoint file is returned as an error in the second slot.
    /// The owner does not replay the ledger.
    pub(crate) fn open(root: &Path) -> Result<(Self, std::result::Result<Option<Checkpoint>, anyhow::Error>)> {
        create_dir(&root.join(CHAIN).join(SEALED))?;
        let owner_lock = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .mode(0o600)
            .open(root.join("owner.lock"))
            .context("open bridge ledger owner lock")?;
        // SAFETY: owner_lock is a live file. Nonblocking flock cannot stall.
        if unsafe { libc::flock(owner_lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(std::io::Error::last_os_error()).context(
                "bridge ledger already has an owner; stop op-grpc-bridge before acknowledge-omitted",
            );
        }
        match fs::remove_file(root.join(CHECKPOINT_TMP)) {
            Ok(()) => tracing::warn!("discarded an unfinished bridge ledger checkpoint"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let current_path = root.join(CHAIN).join(CURRENT);
        let mut current = OpenOptions::new().create(true).read(true).append(true).mode(0o600)
            .open(&current_path).context("open bridge ledger segment")?;
        let mut len = current.metadata()?.len();
        if len > 0 {
            let mut tail = [0_u8; 1];
            current.read_exact_at(&mut tail, len - 1)?;
            if tail[0] != b'\n' {
                // Find the last complete line and cut the torn write.
                let mut bytes = Vec::with_capacity(len as usize);
                current.seek(SeekFrom::Start(0))?;
                current.read_to_end(&mut bytes)?;
                let keep = bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1) as u64;
                tracing::error!(cut = len - keep, "bridge ledger ends in an unacknowledged torn record; truncating it");
                current.set_len(keep)?;
                current.sync_all()?;
                len = keep;
            }
        }
        sync_dir(&root.join(CHAIN))?;
        let checkpoint = read_checkpoint(&root.join(CHECKPOINT));
        let header = checkpoint.as_ref().ok().and_then(|cp| cp.as_ref().map(|cp| cp.header.clone()));
        Ok((Self { state: Arc::new(Mutex::new(State {
            root: root.to_owned(), current, current_len: len, offsets: BTreeMap::new(),
            checkpoint: header, since_checkpoint: 0, owner_lock,
        })) }, checkpoint))
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| anyhow::anyhow!("bridge ledger owner poisoned"))
    }

    fn sealed(root: &Path) -> Result<Vec<Segment>> {
        let mut segments = Vec::new();
        for entry in fs::read_dir(root.join(CHAIN).join(SEALED))? {
            let path = entry?.path();
            match parse_segment(path.clone()) {
                Some(segment) => segments.push(segment),
                None => bail!("unexpected file in bridge ledger sealed segments: {}", path.display()),
            }
        }
        segments.sort_by_key(|segment| segment.first);
        Ok(segments)
    }

    /// The whole chain from genesis is still on the sled.
    pub(crate) fn has_full_history(&self) -> Result<bool> {
        let state = self.lock()?;
        Ok(match Self::sealed(&state.root)?.first() {
            Some(segment) => segment.first == 1,
            // Without sealed history only a genesis checkpoint (or none) is whole.
            None => state.checkpoint.as_ref().is_none_or(|checkpoint| checkpoint.last_event_id == 0),
        })
    }

    pub(crate) fn checkpoint_header(&self) -> Result<Option<CheckpointHeader>> {
        Ok(self.lock()?.checkpoint.clone())
    }

    pub(crate) fn since_checkpoint(&self) -> Result<u64> {
        Ok(self.lock()?.since_checkpoint)
    }

    /// Visit every record after `after`, in order, across sealed segments and
    /// the open one. `visit` decodes and verifies a line and returns its event
    /// id; ids must be contiguous from `after + 1`.
    pub(crate) fn visit_after(&self, after: u64, mut visit: impl FnMut(&str) -> Result<u64>) -> Result<u64> {
        let mut state = self.lock()?;
        let mut expected = after.checked_add(1).context("bridge ledger sequence exhausted")?;
        let mut visited = 0_u64;
        for segment in Self::sealed(&state.root)? {
            if segment.last < expected { continue; }
            ensure!(segment.first == expected, "bridge ledger segment gap before {}", segment.path.display());
            let reader = BufReader::new(File::open(&segment.path)?);
            for line in reader.lines() {
                let line = line?;
                ensure!(visit(&line)? == expected, "bridge ledger sealed segment sequence invalid");
                expected += 1;
                visited += 1;
            }
            ensure!(expected == segment.last + 1, "bridge ledger sealed segment bounds differ from its name");
        }
        // The open segment always starts after the newest checkpoint.
        ensure!(state.checkpoint.as_ref().is_none_or(|checkpoint| checkpoint.last_event_id < expected),
            "bridge ledger history before the checkpoint is missing");
        let mut reader = BufReader::new(File::open(state.root.join(CHAIN).join(CURRENT))?);
        let mut offset = 0_u64;
        let mut line = String::new();
        let mut offsets = BTreeMap::new();
        while offset < state.current_len {
            line.clear();
            let read = reader.read_line(&mut line)? as u64;
            ensure!(read > 0 && line.ends_with('\n'), "bridge ledger segment ended early");
            let body = &line[..line.len() - 1];
            let id = visit(body)?;
            ensure!(id == expected, "bridge ledger sequence invalid");
            offsets.insert(id, (offset, body.len() as u64));
            offset += read;
            expected += 1;
            visited += 1;
        }
        state.offsets = offsets;
        state.since_checkpoint = state.offsets.len() as u64;
        Ok(visited)
    }

    /// Durable append: the record and its newline are fsynced before return.
    pub(crate) fn append(&self, event_id: u64, line: &str) -> Result<()> {
        ensure!(!line.contains('\n'), "bridge ledger record is not one line");
        let mut state = self.lock()?;
        let offset = state.current_len;
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        let written = state.current.write_all(&bytes).and_then(|()| state.current.sync_data());
        if let Err(error) = written {
            // Best effort: never leave a partial line behind a live owner.
            let _ = state.current.set_len(offset).and_then(|()| state.current.sync_data());
            return Err(error).context("bridge ledger append or fsync failed");
        }
        state.current_len = offset + bytes.len() as u64;
        state.offsets.insert(event_id, (offset, line.len() as u64));
        state.since_checkpoint += 1;
        Ok(())
    }

    /// The last complete line of the open segment, as `(event_id, event_hash)`.
    /// Empty when the open segment has no durable bytes. Does not walk sealed
    /// history and does not fold the line into derived state.
    pub(crate) fn open_tail_tip(&self) -> Result<Option<(u64, String)>> {
        let state = self.lock()?;
        if state.current_len == 0 {
            return Ok(None);
        }
        let path = state.root.join(CHAIN).join(CURRENT);
        let len = state.current_len;
        drop(state);
        Ok(Some(last_line_tip(&path, len)?))
    }

    /// Where the next append must link. The open segment wins. When that
    /// segment is empty, the cursor is the last line of the newest sealed
    /// segment. The filename already gives `<first>-<last>`; only that last
    /// line is read. `None` means the sled has no ledger line.
    pub(crate) fn durable_tip(&self) -> Result<Option<(u64, String)>> {
        if let Some(tip) = self.open_tail_tip()? {
            return Ok(Some(tip));
        }
        let state = self.lock()?;
        let Some(newest) = Self::sealed(&state.root)?.into_iter().next_back() else {
            return Ok(None);
        };
        drop(state);
        let len = fs::metadata(&newest.path)
            .with_context(|| format!("stat {}", newest.path.display()))?
            .len();
        ensure!(len > 0, "bridge ledger sealed segment is empty: {}", newest.path.display());
        let (event_id, event_hash) = last_line_tip(&newest.path, len)?;
        ensure!(
            event_id == newest.last,
            "bridge ledger sealed segment {} last line is {event_id}, not {}",
            newest.path.display(),
            newest.last
        );
        Ok(Some((event_id, event_hash)))
    }

    /// Byte index of the open segment. Does not fold lines into derived state.
    /// Lines must carry `record.event.event_id`. An empty segment is a no-op.
    pub(crate) fn index_open_offsets(&self) -> Result<()> {
        let mut state = self.lock()?;
        if state.current_len == 0 {
            state.offsets.clear();
            state.since_checkpoint = 0;
            return Ok(());
        }
        let mut reader = BufReader::new(
            File::open(state.root.join(CHAIN).join(CURRENT)).context("open bridge ledger segment")?,
        );
        let mut offset = 0_u64;
        let mut line = String::new();
        let mut offsets = BTreeMap::new();
        while offset < state.current_len {
            line.clear();
            let read = reader.read_line(&mut line)? as u64;
            ensure!(read > 0 && line.ends_with('\n'), "bridge ledger segment ended early");
            let body = &line[..line.len() - 1];
            let value: serde_json::Value =
                serde_json::from_str(body).context("bridge ledger open line is not JSON")?;
            let id = value
                .pointer("/record/event/event_id")
                .and_then(|id| id.as_u64())
                .context("bridge ledger open line has no event id")?;
            offsets.insert(id, (offset, body.len() as u64));
            offset += read;
        }
        state.since_checkpoint = offsets.len() as u64;
        state.offsets = offsets;
        Ok(())
    }

    /// One record's line by event id (open segment by offset, a sealed
    /// segment by position). Errors when it was pruned.
    pub(crate) fn read_record(&self, event_id: u64) -> Result<String> {
        let state = self.lock()?;
        if let Some((offset, len)) = state.offsets.get(&event_id) {
            let mut bytes = vec![0_u8; *len as usize];
            state.current.read_exact_at(&mut bytes, *offset)?;
            return String::from_utf8(bytes).context("bridge ledger record is not UTF-8");
        }
        let segment = Self::sealed(&state.root)?
            .into_iter()
            .find(|segment| segment.first <= event_id && event_id <= segment.last)
            .context("bridge ledger record is before the retained history")?;
        let index = (event_id - segment.first) as usize;
        BufReader::new(File::open(&segment.path)?)
            .lines()
            .nth(index)
            .context("bridge ledger sealed segment is shorter than its name")?
            .map_err(Into::into)
    }

    /// Seal the open segment and publish a checkpoint for `last_event_id`.
    /// Crash order: the new checkpoint is fsynced as a temp file, the segment
    /// is renamed into sealed/, then the checkpoint is renamed into place.
    /// Any prefix of that order reopens as the previous checkpoint plus a
    /// tail that includes the newly sealed segment.
    pub(crate) fn checkpoint(&self, last_event_id: u64, head_hash: &str, state_bytes: Vec<u8>) -> Result<CheckpointHeader> {
        self.checkpoint_inner(last_event_id, head_hash, state_bytes, false)
    }

    /// Publish a checkpoint at the durable tip. When the open segment is empty
    /// and that tip is already the last line of the newest sealed segment, the
    /// previous checkpoint may be behind it. Does not prune sealed history.
    pub(crate) fn checkpoint_over_gap(&self, last_event_id: u64, head_hash: &str, state_bytes: Vec<u8>) -> Result<CheckpointHeader> {
        self.checkpoint_inner(last_event_id, head_hash, state_bytes, true)
    }

    fn checkpoint_inner(&self, last_event_id: u64, head_hash: &str, state_bytes: Vec<u8>, allow_sealed_tip: bool) -> Result<CheckpointHeader> {
        let mut state = self.lock()?;
        let root = state.root.clone();
        let first = state.offsets.keys().next().copied();
        let tail_last = state.offsets.keys().next_back().copied();
        ensure!(tail_last.is_none_or(|last| last == last_event_id),
            "bridge ledger checkpoint is not at the durable tip");
        let sealed_segment = if let Some(first) = first {
            Some(segment_name(first, last_event_id))
        } else if allow_sealed_tip {
            ensure!(state.current_len == 0, "bridge ledger open segment is not indexed");
            let newest = Self::sealed(&root)?
                .into_iter()
                .next_back()
                .context("bridge ledger has no sealed segment to acknowledge")?;
            ensure!(
                newest.last == last_event_id,
                "bridge ledger sealed tip is {}, not {last_event_id}",
                newest.last
            );
            if let Some(previous) = &state.checkpoint {
                ensure!(
                    previous.last_event_id < last_event_id,
                    "bridge ledger checkpoint is not behind the tip"
                );
            }
            Some(
                newest
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .context("bridge ledger sealed segment name is not utf-8")?
                    .to_owned(),
            )
        } else {
            if let Some(previous) = &state.checkpoint {
                ensure!(previous.last_event_id == last_event_id, "bridge ledger checkpoint is not at the durable tip");
            }
            state.checkpoint.as_ref().and_then(|previous| previous.sealed_segment.clone())
        };
        let header = CheckpointHeader {
            version: CHECKPOINT_VERSION,
            last_event_id,
            head_hash: head_hash.to_owned(),
            state_digest: blake3::hash(&state_bytes).to_hex().to_string(),
            state_bytes: state_bytes.len() as u64,
            sealed_segment: sealed_segment.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        let tmp = root.join(CHECKPOINT_TMP);
        {
            let mut file = OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&tmp)?;
            file.write_all(&serde_json::to_vec(&header)?)?;
            file.write_all(b"\n")?;
            file.write_all(&state_bytes)?;
            file.sync_all()?;
        }
        if let (Some(_), Some(name)) = (first, &sealed_segment) {
            let chain = root.join(CHAIN);
            fs::rename(chain.join(CURRENT), chain.join(SEALED).join(name))?;
            sync_dir(&chain.join(SEALED))?;
            state.current = OpenOptions::new().create(true).read(true).append(true).mode(0o600)
                .open(chain.join(CURRENT))?;
            sync_dir(&chain)?;
            state.current_len = 0;
            state.offsets.clear();
        }
        fs::rename(&tmp, root.join(CHECKPOINT))?;
        sync_dir(&root)?;
        state.checkpoint = Some(header.clone());
        state.since_checkpoint = 0;
        if !allow_sealed_tip && std::env::var("OP_BRIDGE_LEDGER_PRUNE_SEALED").is_ok_and(|value| value.trim() == "1") {
            for segment in Self::sealed(&root)? {
                if segment.last < last_event_id && Some(segment.path.file_name().and_then(|n| n.to_str()).unwrap_or_default()) != sealed_segment.as_deref() {
                    fs::remove_file(&segment.path)?;
                }
            }
            sync_dir(&root.join(CHAIN).join(SEALED))?;
        }
        Ok(header)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: u64) -> String {
        format!("{{\"id\":{id}}}")
    }

    fn id_of(line: &str) -> Result<u64> {
        let value: serde_json::Value = serde_json::from_str(line)?;
        value["id"].as_u64().context("id")
    }

    #[test]
    fn appends_replay_in_order_and_survive_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, checkpoint) = SnowballLedger::open(dir.path()).unwrap();
        assert!(checkpoint.unwrap().is_none());
        for id in 1..=3 { ledger.append(id, &line(id)).unwrap(); }
        assert_eq!(ledger.read_record(2).unwrap(), line(2));
        drop(ledger);
        let (ledger, _) = SnowballLedger::open(dir.path()).unwrap();
        let mut seen = Vec::new();
        assert_eq!(ledger.visit_after(0, |text| { let id = id_of(text)?; seen.push(id); Ok(id) }).unwrap(), 3);
        assert_eq!(seen, vec![1, 2, 3]);
        assert_eq!(ledger.read_record(3).unwrap(), line(3));
    }

    #[test]
    fn checkpoint_seals_the_tail_and_replay_starts_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, _) = SnowballLedger::open(dir.path()).unwrap();
        for id in 1..=4 { ledger.append(id, &line(id)).unwrap(); }
        let header = ledger.checkpoint(4, "head", b"state".to_vec()).unwrap();
        assert_eq!(header.sealed_segment.as_deref(), Some(segment_name(1, 4).as_str()));
        for id in 5..=6 { ledger.append(id, &line(id)).unwrap(); }
        drop(ledger);
        let (ledger, checkpoint) = SnowballLedger::open(dir.path()).unwrap();
        let checkpoint = checkpoint.unwrap().unwrap();
        assert_eq!(checkpoint.header.last_event_id, 4);
        assert_eq!(checkpoint.state, b"state");
        let mut seen = Vec::new();
        ledger.visit_after(4, |text| { let id = id_of(text)?; seen.push(id); Ok(id) }).unwrap();
        assert_eq!(seen, vec![5, 6]);
        // Pre-checkpoint history stays readable from its sealed segment.
        assert_eq!(ledger.read_record(2).unwrap(), line(2));
        assert!(ledger.has_full_history().unwrap());
        // A full replay still walks the sealed history first.
        let mut all = Vec::new();
        ledger.visit_after(0, |text| { let id = id_of(text)?; all.push(id); Ok(id) }).unwrap();
        assert_eq!(all, (1..=6).collect::<Vec<_>>());
    }

    #[test]
    fn tampered_checkpoint_state_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, _) = SnowballLedger::open(dir.path()).unwrap();
        ledger.append(1, &line(1)).unwrap();
        ledger.checkpoint(1, "head", b"state".to_vec()).unwrap();
        drop(ledger);
        let path = dir.path().join(CHECKPOINT);
        let mut bytes = fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&path, bytes).unwrap();
        let (_, checkpoint) = SnowballLedger::open(dir.path()).unwrap();
        assert!(checkpoint.is_err());
    }

    #[test]
    fn torn_unacknowledged_tail_is_cut() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, _) = SnowballLedger::open(dir.path()).unwrap();
        ledger.append(1, &line(1)).unwrap();
        drop(ledger);
        let mut file = OpenOptions::new().append(true).open(dir.path().join(CHAIN).join(CURRENT)).unwrap();
        file.write_all(b"{\"id\":2").unwrap();
        drop(file);
        let (ledger, _) = SnowballLedger::open(dir.path()).unwrap();
        assert_eq!(ledger.visit_after(0, id_of).unwrap(), 1);
        ledger.append(2, &line(2)).unwrap();
        assert_eq!(ledger.read_record(2).unwrap(), line(2));
    }

    #[test]
    fn interrupted_checkpoint_replays_the_sealed_tail_from_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, _) = SnowballLedger::open(dir.path()).unwrap();
        for id in 1..=2 { ledger.append(id, &line(id)).unwrap(); }
        ledger.checkpoint(2, "h2", b"s2".to_vec()).unwrap();
        for id in 3..=5 { ledger.append(id, &line(id)).unwrap(); }
        drop(ledger);
        // Crash after sealing 3..=5 but before the new checkpoint replaced the old.
        let chain = dir.path().join(CHAIN);
        fs::rename(chain.join(CURRENT), chain.join(SEALED).join(segment_name(3, 5))).unwrap();
        fs::write(dir.path().join(CHECKPOINT_TMP), b"partial").unwrap();
        let (ledger, checkpoint) = SnowballLedger::open(dir.path()).unwrap();
        assert_eq!(checkpoint.unwrap().unwrap().header.last_event_id, 2);
        let mut seen = Vec::new();
        ledger.visit_after(2, |text| { let id = id_of(text)?; seen.push(id); Ok(id) }).unwrap();
        assert_eq!(seen, vec![3, 4, 5]);
    }

    #[test]
    fn a_gap_in_sealed_history_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (ledger, _) = SnowballLedger::open(dir.path()).unwrap();
        for id in 1..=2 { ledger.append(id, &line(id)).unwrap(); }
        ledger.checkpoint(2, "h", b"s".to_vec()).unwrap();
        fs::remove_file(dir.path().join(CHAIN).join(SEALED).join(segment_name(1, 2))).unwrap();
        assert!(ledger.visit_after(0, id_of).is_err());
        assert!(ledger.visit_after(2, id_of).is_ok());
    }
}
