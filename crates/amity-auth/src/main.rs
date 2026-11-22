//! `amity-auth SERVICE`: checks the user who runs it with PAM, for the lock screen (design
//! screenshot 05). The shell runs it as a separate program, so that PAM and its modules
//! never run inside the shell. PAM is loaded when it runs (`libpam.so.0`), so nothing of it
//! is needed to build this.
//!
//! The password is read from standard input (to its end); PAM's questions for a secret are
//! answered with it, other questions with nothing. What PAM says to the user ("Touch your
//! security key") is printed on standard output, one line each, as `say: …`. The exit
//! status is 0 when PAM authenticated the user and their account may be used, 1 when it did
//! not (the reason printed as `error: …`), 2 when PAM could not be asked.
//!
//! `AMITY_AUTH_PAM_DIR` names another folder of PAM services instead of `/etc/pam.d` (for
//! checks; it changes nothing that the shell could not do itself).

use std::{
    ffi::{c_char, c_int, c_void, CStr, CString},
    io::{Read, Write},
};

const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;
/// The longest password taken.
const LONGEST: usize = 4096;

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

type Conversation = extern "C" fn(c_int, *mut *const PamMessage, *mut *mut PamResponse, *mut c_void) -> c_int;

#[repr(C)]
struct PamConv {
    conv: Conversation,
    appdata_ptr: *mut c_void,
}

type PamStart = unsafe extern "C" fn(*const c_char, *const c_char, *const PamConv, *mut *mut c_void) -> c_int;
type PamStartConfdir = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    *const PamConv,
    *const c_char,
    *mut *mut c_void,
) -> c_int;
type PamCall = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type PamEnd = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type PamStrerror = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char;

/// PAM's conversation: secrets are answered with the password (`appdata`), what PAM says
/// is printed.
extern "C" fn conversation(
    count: c_int,
    messages: *mut *const PamMessage,
    responses: *mut *mut PamResponse,
    appdata: *mut c_void,
) -> c_int {
    if count <= 0 || count > 32 || messages.is_null() || responses.is_null() {
        return PAM_CONV_ERR;
    }
    // SAFETY: PAM hands `count` messages and frees the answers with free(), so they are
    // allocated with calloc() and strdup(); `appdata` is the password given to pam_start.
    unsafe {
        let answers = libc::calloc(count as usize, std::mem::size_of::<PamResponse>()) as *mut PamResponse;
        if answers.is_null() {
            return PAM_BUF_ERR;
        }
        let password = appdata as *const c_char;
        for index in 0..count as usize {
            let message = *messages.add(index);
            if message.is_null() {
                continue;
            }
            let text = if (*message).msg.is_null() {
                String::new()
            } else {
                CStr::from_ptr((*message).msg).to_string_lossy().into_owned()
            };
            match (*message).msg_style {
                PAM_PROMPT_ECHO_OFF => (*answers.add(index)).resp = libc::strdup(password),
                PAM_PROMPT_ECHO_ON => (*answers.add(index)).resp = libc::strdup(c"".as_ptr()),
                PAM_ERROR_MSG | PAM_TEXT_INFO => {
                    let line: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
                    println!("say: {line}");
                    let _ = std::io::stdout().flush();
                }
                _ => {}
            }
        }
        *responses = answers;
    }
    PAM_SUCCESS
}

/// Looks up a function of the loaded library.
unsafe fn symbol<T>(library: *mut c_void, name: &CStr) -> Option<T> {
    // SAFETY: the caller names a function of `library` whose type is T.
    let found = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!found.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&found) })
}

/// The name of the user who runs this.
fn user_name() -> Option<String> {
    // SAFETY: getpwuid returns a pointer into static storage, read at once.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_name.is_null() {
            return None;
        }
        Some(CStr::from_ptr((*entry).pw_name).to_string_lossy().into_owned())
    }
}

fn main() {
    let code = run();
    std::process::exit(code);
}

fn run() -> i32 {
    let Some(service) = std::env::args().nth(1).filter(|service| {
        !service.is_empty()
            && service.len() <= 64
            && service.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }) else {
        eprintln!("usage: amity-auth SERVICE (the password on standard input)");
        return 2;
    };
    let Some(user) = user_name() else {
        println!("error: the user is not known");
        return 2;
    };
    let mut secret = Vec::new();
    let _ = std::io::stdin().take(LONGEST as u64).read_to_end(&mut secret);
    // A password ends at its first line end, as a terminal would send it.
    if let Some(end) = secret.iter().position(|byte| *byte == b'\n' || *byte == 0) {
        secret.truncate(end);
    }
    let Ok(password) = CString::new(secret.clone()) else {
        println!("error: the password cannot be read");
        return 2;
    };
    secret.iter_mut().for_each(|byte| *byte = 0);
    let result = authenticate(&service, &user, &password);
    // The password does not stay in memory longer than needed.
    let mut bytes = password.into_bytes();
    bytes.iter_mut().for_each(|byte| *byte = 0);
    match result {
        Ok(()) => 0,
        Err((code, why)) => {
            println!("error: {why}");
            code
        }
    }
}

fn authenticate(service: &str, user: &str, password: &CStr) -> Result<(), (i32, String)> {
    // SAFETY: the library is PAM, its functions are called as Linux-PAM declares them, the
    // handle is ended once, and every string outlives the calls.
    unsafe {
        let library = libc::dlopen(c"libpam.so.0".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if library.is_null() {
            return Err((2, "PAM is not installed".to_owned()));
        }
        let start: Option<PamStart> = symbol(library, c"pam_start");
        let start_confdir: Option<PamStartConfdir> = symbol(library, c"pam_start_confdir");
        let authenticate: Option<PamCall> = symbol(library, c"pam_authenticate");
        let account: Option<PamCall> = symbol(library, c"pam_acct_mgmt");
        let end: Option<PamEnd> = symbol(library, c"pam_end");
        let strerror: Option<PamStrerror> = symbol(library, c"pam_strerror");
        let (Some(start), Some(authenticate), Some(account), Some(end)) = (start, authenticate, account, end)
        else {
            return Err((2, "PAM lacks what is needed".to_owned()));
        };
        let words = |handle: *mut c_void, code: c_int| -> String {
            strerror
                .map(|strerror| strerror(handle, code))
                .filter(|text| !text.is_null())
                .map(|text| CStr::from_ptr(text).to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("PAM said {code}"))
        };
        let conv = PamConv {
            conv: conversation,
            appdata_ptr: password.as_ptr() as *mut c_void,
        };
        let service = CString::new(service).map_err(|_| (2, "the service's name is wrong".to_owned()))?;
        let user = CString::new(user).map_err(|_| (2, "the user's name is wrong".to_owned()))?;
        let mut handle: *mut c_void = std::ptr::null_mut();
        let confdir = std::env::var("AMITY_AUTH_PAM_DIR")
            .ok()
            .filter(|dir| std::path::Path::new(dir).is_absolute())
            .and_then(|dir| CString::new(dir).ok());
        let started = match (&confdir, start_confdir) {
            (Some(dir), Some(start_confdir)) => {
                start_confdir(service.as_ptr(), user.as_ptr(), &conv, dir.as_ptr(), &mut handle)
            }
            (Some(_), None) => return Err((2, "this PAM cannot use another folder of services".to_owned())),
            (None, _) => start(service.as_ptr(), user.as_ptr(), &conv, &mut handle),
        };
        if started != PAM_SUCCESS || handle.is_null() {
            return Err((2, words(handle, started)));
        }
        let mut code = authenticate(handle, 0);
        if code == PAM_SUCCESS {
            code = account(handle, 0);
        }
        let result = if code == PAM_SUCCESS {
            Ok(())
        } else {
            Err((1, words(handle, code)))
        };
        end(handle, code);
        result
    }
}
