//! The engine for the browser. JavaScript gives it a repository and gets the
//! statistics as JSON.
//!
//! The interface is small enough to do without a generator: numbers go directly,
//! everything else as bytes in the memory of this module.

mod engine;
mod protocol;

use engine::Repository;
use git_grow_core::data::Data;
use git_grow_core::model::{Result, problem};
use git_grow_core::packs::Bytes;
use git_grow_core::{picture, report, unpack};
use gix_hash::ObjectId;
use protocol::Download;
use std::cell::RefCell;

/// What JavaScript provides.
#[cfg(target_arch = "wasm32")]
mod host {
    #[link(wasm_import_module = "host")]
    unsafe extern "C" {
        /// How far the current step is.
        pub safe fn progress(done: f64, all: f64);
        /// The statistics so far as JSON.
        pub safe fn show(start: *const u8, size: usize, done: f64, all: f64);
        /// Milliseconds since any moment.
        pub safe fn now() -> f64;
        /// Seconds that the clock of the user is ahead of UTC at a time.
        pub safe fn clock_offset(seconds: f64) -> f64;
        pub safe fn crashed(start: *const u8, size: usize);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod host {
    pub fn progress(_: f64, _: f64) {}
    pub fn show(_: *const u8, _: usize, _: f64, _: f64) {}
    pub fn now() -> f64 {
        0.0
    }
    pub fn clock_offset(_: f64) -> f64 {
        0.0
    }
    pub fn crashed(_: *const u8, _: usize) {}
}

#[derive(Default)]
struct State {
    repository: Repository,
    download: Download,
    tip: Option<ObjectId>,
    branch: String,
    card: String,
    /// The result of the last call.
    answer: Vec<u8>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Runs a step. JavaScript finds the answer or the problem with `answer`.
fn step(run: impl FnOnce(&mut State) -> Result<Vec<u8>>) -> bool {
    STATE.with_borrow_mut(|state| {
        let result = run(state);
        let worked = result.is_ok();
        state.answer = result.unwrap_or_else(String::into_bytes);
        worked
    })
}

fn text(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).map_err(problem)
}

/// # Safety
/// `start` has to come from `reserve` with the same size, and JavaScript must
/// not use this memory any more.
unsafe fn take(start: *mut u8, size: usize) -> Vec<u8> {
    // SAFETY: `reserve` made a vector with exactly this capacity.
    unsafe { Vec::from_raw_parts(start, size, size) }
}

/// Starts again with an empty repository.
#[unsafe(no_mangle)]
pub extern "C" fn reset() {
    std::panic::set_hook(Box::new(|info| {
        let message = info.to_string();
        host::crashed(message.as_ptr(), message.len());
    }));
    STATE.set(State::default());
}

/// Memory for JavaScript to write into. The next call gets it back.
#[unsafe(no_mangle)]
pub extern "C" fn reserve(size: usize) -> *mut u8 {
    let mut bytes = std::mem::ManuallyDrop::new(vec![0; size].into_boxed_slice());
    bytes.as_mut_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn answer_start() -> *const u8 {
    STATE.with_borrow(|state| state.answer.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn answer_size() -> usize {
    STATE.with_borrow(|state| state.answer.len())
}

/// Answers with the request for the main branch.
#[unsafe(no_mangle)]
pub extern "C" fn refs_request() -> bool {
    step(|_| Ok(protocol::refs_request()))
}

/// Takes the answer to that request and answers with the next request.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fetch_request(start: *mut u8, size: usize, depth: u32) -> bool {
    // SAFETY: passed on to the caller.
    let refs = unsafe { take(start, size) };
    step(|state| {
        let (tip, branch) = protocol::read_refs(&refs)?;
        (state.tip, state.branch) = (Some(tip), branch);
        Ok(protocol::fetch_request(tip, depth))
    })
}

/// Takes a piece of the answer to the second request.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn receive(start: *mut u8, size: usize) -> bool {
    // SAFETY: passed on to the caller.
    let data = unsafe { take(start, size) };
    step(|state| state.download.add(&data).map(|()| Vec::new()))
}

/// The download is complete.
#[unsafe(no_mangle)]
pub extern "C" fn unpack() -> bool {
    step(|state| {
        let download = std::mem::take(&mut state.download);
        if download.pack.is_empty() {
            return Err("The server did not send the repository.".into());
        }
        let index =
            unpack::index(&download.pack, |done, all| host::progress(done as f64, all as f64))?;
        let packs = &mut state.repository.packs;
        packs.ends.extend(download.ends);
        packs.without_large_files = true;
        packs.add_indexed(index, Bytes::Memory(download.pack))?;
        Ok(Vec::new())
    })
}

/// Takes a pack file with its index from a folder of the user.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_pack(
    index: *mut u8,
    index_size: usize,
    pack: *mut u8,
    pack_size: usize,
) -> bool {
    // SAFETY: passed on to the caller.
    let (index, pack) = unsafe { (take(index, index_size), take(pack, pack_size)) };
    step(|state| {
        state.repository.packs.add(Bytes::Memory(index), Bytes::Memory(pack))?;
        Ok(Vec::new())
    })
}

/// Takes a single object: its id with 40 characters and then the content of its
/// file.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_object(start: *mut u8, size: usize) -> bool {
    // SAFETY: passed on to the caller.
    let data = unsafe { take(start, size) };
    step(|state| {
        let (id, file) = data.split_at_checked(40).ok_or("An object file is too short.")?;
        let id = ObjectId::from_hex(id).map_err(problem)?;
        state.repository.loose.0.insert(id, unpack::loose(file)?);
        Ok(Vec::new())
    })
}

/// Takes the newest commit, the branch and the commits where a limited history
/// ends, one on each line.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_branch(start: *mut u8, size: usize) -> bool {
    // SAFETY: passed on to the caller.
    let data = unsafe { take(start, size) };
    step(|state| {
        let data = text(data)?;
        let mut lines = data.lines();
        let id = |line: &str| ObjectId::from_hex(line.as_bytes()).map_err(problem);
        state.tip = Some(id(lines.next().unwrap_or_default())?);
        state.branch = lines.next().unwrap_or("HEAD").to_owned();
        for line in lines.filter(|line| !line.is_empty()) {
            state.repository.packs.ends.insert(id(line)?);
        }
        Ok(Vec::new())
    })
}

/// Reads the history. Takes the name of the repository and the start of links
/// to commits, one on each line. Answers with the statistics.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn read_history(start: *mut u8, size: usize) -> bool {
    // SAFETY: passed on to the caller.
    let names = unsafe { take(start, size) };
    step(|state| {
        let names = text(names)?;
        let (name, web) = names.split_once('\n').unwrap_or((&names, ""));
        let web = (!web.is_empty()).then_some(web);
        let json = |data: &mut Data| {
            data.update_steps(|time| host::clock_offset(time as f64) as i64);
            report::json(data, name, &state.branch, web)
        };
        let tip = state.tip.ok_or("There is no commit to read.")?;
        // Often enough to look alive, but the work comes first.
        const PAUSE: f64 = 250.0;
        let mut last = host::now();
        let mut data = engine::read(&state.repository, tip, &mut |data, done, all| {
            host::progress(done as f64, all as f64);
            if done > 0 && host::now() - last > PAUSE {
                if let Ok(json) = json(data) {
                    host::show(json.as_ptr(), json.len(), done as f64, all as f64);
                }
                last = host::now();
            }
        })?;
        if data.files.is_empty() && data.commits.iter().all(|commit| commit.growth.is_empty()) {
            return Err("There is no code in this repository that git-grow knows.".into());
        }
        let json = json(&mut data)?;
        state.card = picture::draw_card(&data, name);
        Ok(json.into_bytes())
    })
}

/// Answers with a picture of the last history, to share it.
#[unsafe(no_mangle)]
pub extern "C" fn card() -> bool {
    step(|state| Ok(std::mem::take(&mut state.card).into_bytes()))
}
