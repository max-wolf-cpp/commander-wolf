use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows_core::{ComObject, HRESULT, PCWSTR, Ref, Result as WinResult, implement};

pub(super) fn recycle(path: &Path) -> Result<(), String> {
    if let Some(Component::Prefix(prefix)) = path.components().next()
        && matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    {
        return Err("The Windows Recycle Bin is unavailable on UNC shares".into());
    }

    let mut wide = path.as_os_str().encode_wide().collect::<Vec<_>>();
    if wide.contains(&0) {
        return Err("Invalid Windows path".into());
    }
    wide.push(0);
    recycle_item(&wide).map_err(|error| {
        if error.code() == E_ABORT {
            "Windows could not move the item to the Recycle Bin.".into()
        } else {
            error.to_string()
        }
    })
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Created only after successful initialization on this worker thread.
        unsafe { CoUninitialize() };
    }
}

fn recycle_item(path: &[u16]) -> WinResult<()> {
    // SAFETY: The path remains NUL-terminated for the call. Shell interfaces are
    // used on the worker's STA and released before its COM apartment is closed.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let sink = ComObject::new(RecycleOnly(AtomicBool::new(false)));
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None)?;
        let operation: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        operation.SetOperationFlags(
            FOF_NO_UI | FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE,
        )?;
        operation.DeleteItem(&item, &sink.to_interface::<IFileOperationProgressSink>())?;
        operation.PerformOperations()?;
        if operation.GetAnyOperationsAborted()?.as_bool() || !sink.0.load(Ordering::Acquire) {
            return Err(E_ABORT.into());
        }
    }
    Ok(())
}

// Windows can propose a direct delete when recycling is unavailable. Veto it
// before the shell changes the item, including for a silent operation.
#[implement(IFileOperationProgressSink)]
struct RecycleOnly(AtomicBool);

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> WinResult<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        result: HRESULT,
        recycled: Ref<IShellItem>,
    ) -> WinResult<()> {
        result.ok()?;
        self.0.store(!recycled.is_null(), Ordering::Release);
        Ok(())
    }

    fn StartOperations(&self) -> WinResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, result: HRESULT) -> WinResult<()> {
        result.ok()
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_must_request_recycling_and_report_a_recycled_item() {
        let sink = ComObject::new(RecycleOnly(AtomicBool::new(false)));
        let recycle = TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32;
        assert_eq!(
            sink.PreDeleteItem(0, Ref::default()).unwrap_err().code(),
            E_ABORT
        );
        assert!(sink.PreDeleteItem(recycle, Ref::default()).is_ok());
        sink.PostDeleteItem(recycle, Ref::default(), HRESULT(0), Ref::default())
            .unwrap();
        assert!(!sink.0.load(Ordering::Acquire));
    }

    #[test]
    fn unc_paths_are_rejected_before_contacting_the_shell() {
        for path in [r"\\server\share\entry", r"\\?\UNC\server\share\entry"] {
            assert!(recycle(Path::new(path)).unwrap_err().contains("UNC"));
        }
    }
}
