//! Windows primitives for a protected staging file and atomic replacement with recovery.
use cap_std::fs::{Dir, File, OpenOptions, OpenOptionsExt};
use std::{
    ffi::OsString,
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::AsRawHandle,
    },
    path::PathBuf,
    ptr,
};
use windows_sys::Win32::{
    Foundation::{ERROR_UNABLE_TO_MOVE_REPLACEMENT_2, GENERIC_READ, GENERIC_WRITE, LocalFree},
    Security::{
        ACL,
        Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SE_FILE_OBJECT, SetSecurityInfo,
        },
        DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION,
    },
    Storage::FileSystem::{GetFinalPathNameByHandleW, ReplaceFileW, WRITE_DAC},
};

pub fn allow_private_acl(options: &mut OpenOptions) {
    options.access_mode(GENERIC_READ | GENERIC_WRITE | WRITE_DAC);
}

pub fn original_was_moved(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 as i32)
}

pub fn protect(file: &File) -> io::Result<()> {
    // Owner, Local System and administrators. Disable inherited access before writing secrets.
    let sddl: Vec<_> = "D:P(A;;FA;;;OW)(A;;FA;;;SY)(A;;FA;;;BA)"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut descriptor = ptr::null_mut();
    // SAFETY: the terminated SDDL and writable output pointer live through the call.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut present = 0;
    let mut defaulted = 0;
    let mut acl: *mut ACL = ptr::null_mut();
    // SAFETY: the descriptor is the live API allocation and output pointers are writable.
    let found =
        unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) };
    let result = if found != 0 && present != 0 && !acl.is_null() {
        // SAFETY: the ACL points into the still-live descriptor, and the file handle is owned by the caller.
        let status = unsafe {
            SetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                acl,
                ptr::null(),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status as i32))
        }
    } else {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    };
    // SAFETY: Windows allocated this descriptor with LocalAlloc. It is no longer referenced.
    unsafe { LocalFree(descriptor) };
    result
}

pub fn replace_file(dir: &Dir, target: &str, staged: &str, recovery: &str) -> io::Result<()> {
    let mut buffer = vec![0u16; 32768];
    // SAFETY: the directory handle is valid for the call and the buffer is writable at the supplied length.
    let size = unsafe {
        GetFinalPathNameByHandleW(
            dir.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    if size >= buffer.len() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let parent = PathBuf::from(OsString::from_wide(&buffer[..size]));
    let full = |name: &str| {
        parent
            .join(name)
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let (target, staged, recovery) = (full(target), full(staged), full(recovery));
    // SAFETY: all paths are terminated and refer to fixed names or exclusive staging names
    // inside the opened home. Optional reserved arguments are null.
    if unsafe {
        ReplaceFileW(
            target.as_ptr(),
            staged.as_ptr(),
            recovery.as_ptr(),
            0,
            ptr::null(),
            ptr::null(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
