use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use std::sync::OnceLock;

use libloading::Library;

// Load the desktop service on demand so headless installations still start.
static GIO: OnceLock<Result<Library, String>> = OnceLock::new();

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

type NewFile = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type Trash = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int;
type Unref = unsafe extern "C" fn(*mut c_void);
type FreeError = unsafe extern "C" fn(*mut GError);

pub(super) fn trash(path: &Path) -> Result<(), String> {
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let gio = GIO
        .get_or_init(|| {
            // SAFETY: Use the system GIO ABI and keep it loaded for the life of the process.
            unsafe { Library::new("libgio-2.0.so.0") }.map_err(|e| format!("GIO unavailable: {e}"))
        })
        .as_ref()
        .map_err(String::clone)?;

    // SAFETY: These signatures match GIO 2 and GLib. Resolve all functions before
    // acquiring the file. Both the owned GFile and any GError are released once.
    unsafe {
        let new_file = gio
            .get::<NewFile>(c"g_file_new_for_path")
            .map_err(|e| e.to_string())?;
        let trash_file = gio
            .get::<Trash>(c"g_file_trash")
            .map_err(|e| e.to_string())?;
        let unref = gio
            .get::<Unref>(c"g_object_unref")
            .map_err(|e| e.to_string())?;
        let free_error = gio
            .get::<FreeError>(c"g_error_free")
            .map_err(|e| e.to_string())?;

        let file = new_file(path.as_ptr());
        if file.is_null() {
            return Err("GIO could not open the file".into());
        }

        let mut error = ptr::null_mut();
        let moved = trash_file(file, ptr::null_mut(), &mut error);
        unref(file);
        if !error.is_null() {
            let message = CStr::from_ptr((*error).message)
                .to_string_lossy()
                .into_owned();
            free_error(error);
            return Err(message);
        }
        if moved == 0 {
            return Err("GIO could not move the entry to Trash".into());
        }
    }

    Ok(())
}
