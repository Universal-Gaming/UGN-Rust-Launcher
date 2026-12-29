//! Secret-bearing files start private, even when their parent directory is shared.
use std::{fs::File, io, path::Path};

#[cfg(not(windows))]
pub(super) fn create(path: &Path) -> io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle},
    };
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        Security::{
            AddAccessAllowedAce, GetKernelObjectSecurity, GetLengthSid,
            GetSecurityDescriptorControl, GetTokenInformation, InitializeAcl,
            InitializeSecurityDescriptor, SetSecurityDescriptorControl, SetSecurityDescriptorDacl,
            TokenUser, ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, DACL_SECURITY_INFORMATION, PSID,
            SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER,
        },
        Storage::FileSystem::{
            CreateFileW, CREATE_NEW, FILE_ALL_ACCESS, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    pub(super) struct User(Vec<usize>);
    impl User {
        pub(super) fn current() -> io::Result<Self> {
            let mut token = std::ptr::null_mut();
            // SAFETY: the output handle is owned by us and immediately wrapped for cleanup.
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let token = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(token) };
            let mut needed = 0;
            unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenUser,
                    std::ptr::null_mut(),
                    0,
                    &mut needed,
                );
            }
            if needed == 0 {
                return Err(io::Error::last_os_error());
            }
            // Pointer-aligned storage for TOKEN_USER and its trailing SID.
            let mut bytes = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
            if unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenUser,
                    bytes.as_mut_ptr().cast(),
                    needed,
                    &mut needed,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(bytes))
        }

        pub(super) fn sid(&self) -> PSID {
            // SAFETY: GetTokenInformation populated this aligned buffer with TOKEN_USER.
            unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
        }
    }

    pub(super) fn create(path: &Path) -> io::Result<File> {
        let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
        if name.contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        name.push(0);
        let user = User::current()?;
        // ACCESS_ALLOWED_ACE includes the first DWORD of its variable-length SID.
        let length = size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>()
            + unsafe { GetLengthSid(user.sid()) } as usize;
        let mut acl = vec![0u32; length.div_ceil(size_of::<u32>())];
        let acl_ptr = acl.as_mut_ptr().cast::<ACL>();
        let mut descriptor: SECURITY_DESCRIPTOR = unsafe { std::mem::zeroed() };
        let sd = (&mut descriptor as *mut SECURITY_DESCRIPTOR).cast();
        // SAFETY: all buffers remain live through CreateFileW. The protected DACL contains
        // only this user's allow ACE; no parent grants are inherited, even temporarily.
        let configured = unsafe {
            InitializeAcl(acl_ptr, (acl.len() * size_of::<u32>()) as u32, ACL_REVISION) != 0
                && AddAccessAllowedAce(acl_ptr, ACL_REVISION, FILE_ALL_ACCESS, user.sid()) != 0
                && InitializeSecurityDescriptor(sd, 1) != 0
                && SetSecurityDescriptorDacl(sd, 1, acl_ptr, 0) != 0
                && SetSecurityDescriptorControl(sd, SE_DACL_PROTECTED, SE_DACL_PROTECTED) != 0
        };
        if !configured {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                FILE_GENERIC_WRITE,
                0,
                &attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateFileW returned a new owned file handle.
        let file = unsafe { File::from_raw_handle(handle) };
        // FAT/exFAT can ignore the supplied descriptor. Fail before writing any secret
        // if the filesystem did not retain its protected DACL.
        if let Err(error) = verify_protection(&file) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(error);
        }
        Ok(file)
    }

    fn verify_protection(file: &File) -> io::Result<()> {
        let mut needed = 0;
        unsafe {
            GetKernelObjectSecurity(
                file.as_raw_handle(),
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                0,
                &mut needed,
            );
        }
        if needed == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut bytes = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
        let sd = bytes.as_mut_ptr().cast();
        let (mut control, mut revision) = (0, 0);
        if unsafe {
            GetKernelObjectSecurity(
                file.as_raw_handle(),
                DACL_SECURITY_INFORMATION,
                sd,
                needed,
                &mut needed,
            ) == 0
                || GetSecurityDescriptorControl(sd, &mut control, &mut revision) == 0
        } {
            return Err(io::Error::last_os_error());
        }
        if control & SE_DACL_PROTECTED == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn files_allow_only_the_current_user_and_do_not_inherit_parent_grants() {
        use windows_sys::Win32::Security::{
            EqualSid, GetAce, GetFileSecurityW, GetSecurityDescriptorControl,
            GetSecurityDescriptorDacl, DACL_SECURITY_INFORMATION, INHERITED_ACE,
        };
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.json");
        {
            use std::io::Write;
            let mut file = create(&path).unwrap();
            file.write_all(b"private session").unwrap();
        }
        assert_eq!(
            create(&path).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"private session");
        let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut needed = 0;
        unsafe {
            GetFileSecurityW(
                name.as_ptr(),
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                0,
                &mut needed,
            );
        }
        assert!(needed > 0);
        let mut bytes = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
        let sd = bytes.as_mut_ptr().cast();
        assert_ne!(
            unsafe {
                GetFileSecurityW(
                    name.as_ptr(),
                    DACL_SECURITY_INFORMATION,
                    sd,
                    needed,
                    &mut needed,
                )
            },
            0
        );
        let (mut control, mut revision) = (0, 0);
        assert_ne!(
            unsafe { GetSecurityDescriptorControl(sd, &mut control, &mut revision) },
            0
        );
        assert_ne!(control & SE_DACL_PROTECTED, 0);
        let (mut present, mut defaulted) = (0, 0);
        let mut acl = std::ptr::null_mut();
        assert_ne!(
            unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut acl, &mut defaulted) },
            0
        );
        assert_ne!(present, 0);
        assert!(!acl.is_null());
        assert_eq!(unsafe { (*acl).AceCount }, 1);
        let mut ace = std::ptr::null_mut();
        assert_ne!(unsafe { GetAce(acl, 0, &mut ace) }, 0);
        let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
        assert_eq!(unsafe { (*ace).Header.AceFlags } as u32 & INHERITED_ACE, 0);
        let sid = unsafe { std::ptr::addr_of!((*ace).SidStart).cast_mut().cast() };
        assert_ne!(unsafe { EqualSid(sid, User::current().unwrap().sid()) }, 0);
    }
}

#[cfg(windows)]
pub(super) fn create(path: &Path) -> io::Result<File> {
    windows::create(path)
}
