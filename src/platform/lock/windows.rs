use std::collections::BTreeSet;
use std::ffi::c_void;
use std::fs::File;
use std::io::pipe;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::{Component, Path, PathBuf};
use std::process::ExitStatus;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, HLOCAL, LUID, LocalFree, SetHandleInformation};
use windows::Win32::Security::Authorization::{
    ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT, SetEntriesInAclW,
    SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_FLAGS, ACE_HEADER, ACL, AdjustTokenPrivileges, CreateRestrictedToken, CreateWellKnownSid,
    DACL_SECURITY_INFORMATION, DISABLE_MAX_PRIVILEGE, EqualSid, GetAce, GetTokenInformation, LUA_TOKEN, LUID_AND_ATTRIBUTES,
    LookupPrivilegeValueW, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID, SE_PRIVILEGE_ENABLED, SID_AND_ATTRIBUTES,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DEFAULT_DACL, TOKEN_DUPLICATE, TOKEN_GROUPS, TOKEN_PRIVILEGES,
    TOKEN_QUERY, TokenDefaultDacl, TokenGroups, WRITE_RESTRICTED, WinWorldSid,
};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, READ_CONTROL,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PRIORITY_CLASS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW,
    CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess, INFINITE,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, OpenProcessToken, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result, w};

use super::{Begun, Stream};
use crate::bounds::{Bounds, Lock};
use crate::platform::shell;

const LARGE: usize = 20_000;
const EVERYTHING: u32 = 0x1000_0000;
const OF_THIS_SESSION: u32 = 0xC000_0000;
const STOPPED: u32 = 1;
const CANNOT_LOCK: &str = "Windows cannot lock a command to that folder, so nothing was run. Call run_command again with unlocked true, and the user is asked.";

static OPENED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

struct Sid(PSID);

impl Drop for Sid {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

struct List(*mut ACL);

impl Drop for List {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.cast()))) };
    }
}

fn owned(handle: HANDLE) -> OwnedHandle {
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}

fn raw(handle: &impl AsRawHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

fn home() -> Option<PathBuf> {
    crate::files::home()?.canonicalize().ok()
}

fn usual(path: &Path) -> String {
    let path = path.to_string_lossy();
    match path.strip_prefix(r"\\?\UNC\") {
        Some(shared) => format!(r"\\{shared}"),
        None => path.trim_start_matches(r"\\?\").to_string(),
    }
}

fn small(folder: &Path) -> bool {
    let (mut waiting, mut seen) = (vec![folder.to_path_buf()], 0);
    while let Some(place) = waiting.pop() {
        for item in std::fs::read_dir(place).into_iter().flatten().flatten() {
            seen += 1;
            if seen > LARGE {
                return false;
            }
            if item.file_type().is_ok_and(|kind| kind.is_dir()) {
                waiting.push(item.path());
            }
        }
    }
    true
}

fn lockable(lock: &Lock) -> Option<&PathBuf> {
    let inside = lock.inside.as_ref()?;
    let deep = inside.components().filter(|part| matches!(part, Component::Normal(_))).count() > 0;
    let holds_home = home().is_none_or(|home| home.starts_with(inside));
    (deep && !holds_home && (OPENED.lock().contains(inside) || small(inside))).then_some(inside)
}

pub fn holds(lock: &Lock) -> bool {
    lockable(lock).is_some()
}

fn name_of(folder: &Path) -> String {
    let letters = folder.to_string_lossy().to_lowercase();
    let hash = Sha256::digest(letters.as_bytes());
    let parts: Vec<String> = hash.chunks_exact(4).take(4).map(|four| u32::from_le_bytes([four[0], four[1], four[2], four[3]]).to_string()).collect();
    format!("S-1-5-21-{}", parts.join("-"))
}

fn sid_of(name: &str) -> Result<Sid> {
    let mut sid = PSID::default();
    unsafe { ConvertStringSidToSidW(&HSTRING::from(name), &mut sid) }?;
    Ok(Sid(sid))
}

fn everyone() -> Result<Vec<u8>> {
    let mut size = 68;
    let mut sid = vec![0u8; size as usize];
    unsafe { CreateWellKnownSid(WinWorldSid, None, Some(PSID(sid.as_mut_ptr().cast())), &mut size) }?;
    Ok(sid)
}

fn entry(sid: PSID, rights: u32, inherited: ACE_FLAGS) -> EXPLICIT_ACCESS_W {
    EXPLICIT_ACCESS_W {
        grfAccessPermissions: rights,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: inherited,
        Trustee: TRUSTEE_W {
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: PWSTR(sid.0.cast()),
            ..Default::default()
        },
    }
}

fn has_entry(list: *const ACL, sid: PSID) -> bool {
    let count = if list.is_null() { 0 } else { unsafe { (*list).AceCount } };
    (0..u32::from(count)).any(|at| {
        let mut found: *mut c_void = std::ptr::null_mut();
        if unsafe { GetAce(list, at, &mut found) }.is_err() || found.is_null() {
            return false;
        }
        let kind = unsafe { (*found.cast::<ACE_HEADER>()).AceType };
        let its = unsafe { &raw mut (*found.cast::<ACCESS_ALLOWED_ACE>()).SidStart };
        kind == 0 && unsafe { EqualSid(PSID(its.cast()), sid) }.is_ok()
    })
}

fn open_to(folder: &Path, sid: PSID) -> Result<()> {
    let name = HSTRING::from(usual(folder));
    let mut now: *mut ACL = std::ptr::null_mut();
    let mut whole = PSECURITY_DESCRIPTOR::default();
    unsafe { GetNamedSecurityInfoW(&name, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut now), None, &mut whole) }.ok()?;
    let _whole = Descriptor(whole);
    if has_entry(now, sid) {
        return Ok(());
    }
    let rights = FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_GENERIC_EXECUTE | DELETE | FILE_DELETE_CHILD;
    let mut list = List(std::ptr::null_mut());
    unsafe { SetEntriesInAclW(Some(&[entry(sid, rights.0, SUB_CONTAINERS_AND_OBJECTS_INHERIT)]), Some(now), &mut list.0) }.ok()?;
    unsafe { SetNamedSecurityInfoW(&name, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(list.0), None) }.ok()
}

fn session_sid(token: HANDLE) -> Result<Vec<u8>> {
    let mut size = 0;
    let _ = unsafe { GetTokenInformation(token, TokenGroups, None, 0, &mut size) };
    let mut room = vec![0u64; (size as usize).div_ceil(8)];
    unsafe { GetTokenInformation(token, TokenGroups, Some(room.as_mut_ptr().cast()), size, &mut size) }?;
    let groups = room.as_ptr().cast::<TOKEN_GROUPS>();
    let (count, first) = unsafe { ((*groups).GroupCount as usize, (&raw const (*groups).Groups).cast::<SID_AND_ATTRIBUTES>()) };
    let found = (0..count).map(|at| unsafe { *first.add(at) }).find(|group| group.Attributes & OF_THIS_SESSION == OF_THIS_SESSION);
    let sid = found.ok_or_else(Error::from_thread)?.Sid.0.cast::<u8>();
    let length = 8 + 4 * unsafe { *sid.add(1) } as usize;
    Ok(unsafe { std::slice::from_raw_parts(sid, length) }.to_vec())
}

fn may_pass_folders(token: HANDLE) -> Result<()> {
    let mut id = LUID::default();
    unsafe { LookupPrivilegeValueW(PCWSTR::null(), w!("SeChangeNotifyPrivilege"), &mut id) }?;
    let wanted = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }],
    };
    unsafe { AdjustTokenPrivileges(token, false, Some(&wanted), 0, None, None) }
}

fn locked_token(folder: PSID) -> Result<OwnedHandle> {
    let wanted = TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID | TOKEN_ADJUST_PRIVILEGES;
    let mut own = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), wanted, &mut own) }?;
    let own = owned(own);
    let (mut session, mut everyone) = (session_sid(raw(&own))?, everyone()?);
    let session = PSID(session.as_mut_ptr().cast());
    let only = [folder, session, PSID(everyone.as_mut_ptr().cast())].map(|sid| SID_AND_ATTRIBUTES { Sid: sid, Attributes: 0 });
    let mut token = HANDLE::default();
    unsafe { CreateRestrictedToken(raw(&own), DISABLE_MAX_PRIVILEGE | LUA_TOKEN | WRITE_RESTRICTED, None, None, Some(&only), &mut token) }?;
    let token = owned(token);
    let owner = sid_of("S-1-3-4")?;
    let mut list = List(std::ptr::null_mut());
    let entries = [entry(session, EVERYTHING, NO_INHERITANCE), entry(owner.0, READ_CONTROL.0, NO_INHERITANCE)];
    unsafe { SetEntriesInAclW(Some(&entries), None, &mut list.0) }.ok()?;
    let own_things = TOKEN_DEFAULT_DACL { DefaultDacl: list.0 };
    let size = size_of::<TOKEN_DEFAULT_DACL>() as u32;
    unsafe { SetTokenInformation(raw(&token), TokenDefaultDacl, (&raw const own_things).cast(), size) }?;
    may_pass_folders(raw(&token))?;
    Ok(token)
}

fn group(limits: JOB_OBJECT_LIMIT, memory: Option<u64>) -> Result<OwnedHandle> {
    let job = owned(unsafe { CreateJobObjectW(None, PCWSTR::null()) }?);
    let mut rules = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    rules.BasicLimitInformation.LimitFlags = limits;
    rules.BasicLimitInformation.PriorityClass = BELOW_NORMAL_PRIORITY_CLASS.0;
    if let Some(memory) = memory {
        rules.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
        rules.JobMemoryLimit = usize::try_from(memory).unwrap_or(usize::MAX);
    }
    let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
    unsafe { SetInformationJobObject(raw(&job), JobObjectExtendedLimitInformation, (&raw const rules).cast(), size) }?;
    Ok(job)
}

pub struct Hold {
    job: Arc<OwnedHandle>,
}

impl Hold {
    pub fn end(&self, _: bool) {
        let _ = unsafe { TerminateJobObject(raw(&*self.job), STOPPED) };
    }

    pub fn memory(&self) -> u64 {
        let mut rules = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        let read = unsafe {
            QueryInformationJobObject(Some(raw(&*self.job)), JobObjectExtendedLimitInformation, (&raw mut rules).cast(), size, None)
        };
        if read.is_ok() { rules.PeakJobMemoryUsed as u64 } else { 0 }
    }
}

fn quoted(word: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for letter in word.chars() {
        match letter {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(letter);
    }
    out + &"\\".repeat(slashes) + "\""
}

struct Given {
    room: Vec<u64>,
    handles: Box<[HANDLE]>,
}

impl Given {
    fn new(handles: Box<[HANDLE]>) -> Result<Self> {
        for handle in &handles {
            unsafe { SetHandleInformation(*handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
        }
        let mut size = 0;
        let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut size) };
        let mut given = Self { room: vec![0; size.div_ceil(8)], handles };
        unsafe { InitializeProcThreadAttributeList(Some(given.list()), 1, None, &mut size) }?;
        let (first, bytes) = (given.handles.as_ptr().cast(), size_of_val(&*given.handles));
        unsafe { UpdateProcThreadAttribute(given.list(), 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(first), bytes, None, None) }?;
        Ok(given)
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.room.as_mut_ptr().cast())
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

fn line_for(command: &str, passing: Option<&Path>) -> Vec<u16> {
    let held = passing.map(|folder| {
        let folder = usual(folder).replace('\'', "''");
        format!("$env:TEMP='{folder}'; $env:TMP='{folder}'; ")
    });
    let shell = shell::shell(&(held.unwrap_or_default() + command));
    let words = std::iter::once(shell.get_program()).chain(shell.get_args());
    let line: Vec<String> = words.map(|word| quoted(&word.to_string_lossy())).collect();
    line.join(" ").encode_utf16().chain([0]).collect()
}

fn launch(line: &mut [u16], folder: Option<&Path>, token: Option<&OwnedHandle>, memory: Option<u64>) -> Result<Begun> {
    static ALL: OnceLock<Option<OwnedHandle>> = OnceLock::new();
    let nothing = File::open("NUL")?;
    let (out, out_end) = pipe()?;
    let (err, err_end) = pipe()?;
    let streams = [raw(&nothing), raw(&out_end), raw(&err_end)];
    let mut given = Given::new(Box::new(streams))?;
    let mut start = STARTUPINFOEXW::default();
    start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    start.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [start.StartupInfo.hStdInput, start.StartupInfo.hStdOutput, start.StartupInfo.hStdError] = streams;
    start.lpAttributeList = given.list();
    let how = CREATE_NO_WINDOW | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT;
    let place = folder.map(|folder| HSTRING::from(usual(folder)));
    let place = place.as_ref().map_or(PCWSTR::null(), |place| PCWSTR(place.as_ptr()));
    let line = Some(PWSTR(line.as_mut_ptr()));
    let mut made = PROCESS_INFORMATION::default();
    match token {
        Some(token) => unsafe {
            CreateProcessAsUserW(Some(raw(token)), PCWSTR::null(), line, None, None, true, how, None, place, &start.StartupInfo, &mut made)
        },
        None => unsafe { CreateProcessW(PCWSTR::null(), line, None, None, true, how, None, place, &start.StartupInfo, &mut made) },
    }?;
    let (process, thread) = (owned(made.hProcess), owned(made.hThread));
    let all = ALL.get_or_init(|| group(JOB_OBJECT_LIMIT::default(), None).ok());
    let job = group(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PRIORITY_CLASS, memory).and_then(|job| {
        if let Some(all) = all {
            limit_all(all, memory)?;
            unsafe { AssignProcessToJobObject(raw(all), raw(&process)) }?;
        }
        unsafe { AssignProcessToJobObject(raw(&job), raw(&process)) }?;
        Ok(job)
    });
    let job = match job {
        Ok(job) => Arc::new(job),
        Err(problem) => {
            let _ = unsafe { TerminateProcess(raw(&process), STOPPED) };
            return Err(problem);
        }
    };
    unsafe { ResumeThread(raw(&thread)) };
    Ok(Begun {
        streams: [Some(Box::new(out) as Stream), Some(Box::new(err) as Stream)],
        hold: Hold { job },
        end: Box::new(move || {
            unsafe { WaitForSingleObject(raw(&process), INFINITE) };
            let mut code = 0;
            unsafe { GetExitCodeProcess(raw(&process), &mut code) }?;
            Ok(ExitStatus::from_raw(code))
        }),
    })
}

fn limit_all(all: &OwnedHandle, memory: Option<u64>) -> Result<()> {
    let mut rules = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    if let Some(memory) = memory {
        rules.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_JOB_MEMORY;
        rules.JobMemoryLimit = usize::try_from(memory).unwrap_or(usize::MAX);
    }
    let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
    unsafe { SetInformationJobObject(raw(all), JobObjectExtendedLimitInformation, (&raw const rules).cast(), size) }
}

fn locked_to(folder: &Path, also: &[PathBuf]) -> Result<(OwnedHandle, PathBuf)> {
    let name = name_of(folder);
    let sid = sid_of(&name)?;
    let passing = crate::paths::app_root().join("command-files").join(name);
    std::fs::create_dir_all(&passing)?;
    let also = also.iter().map(PathBuf::as_path).filter(|place| place.is_dir());
    for place in [folder, &passing] {
        open_to(place, sid.0)?;
    }
    for place in also.filter(|place| OPENED.lock().contains(*place) || small(place)) {
        open_to(place, sid.0)?;
        OPENED.lock().insert(place.to_path_buf());
    }
    OPENED.lock().insert(folder.to_path_buf());
    Ok((locked_token(sid.0)?, passing))
}

pub fn begin(command: &str, folder: Option<&Path>, bounds: &Bounds) -> std::result::Result<Begun, String> {
    let failed = |problem: Error| format!("The command could not start: {problem}");
    let locked = match lockable(&bounds.lock) {
        Some(inside) => Some(locked_to(inside, &bounds.lock.also).map_err(|_| CANNOT_LOCK.to_string())?),
        None => None,
    };
    let (token, passing) = locked.map_or((None, None), |(token, passing)| (Some(token), Some(passing)));
    let mut line = line_for(command, passing.as_deref());
    launch(&mut line, folder, token.as_ref(), bounds.memory).map_err(failed)
}
