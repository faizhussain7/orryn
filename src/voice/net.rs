use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};

const VERSION: u32 = 17;
const FLOAT: c_int = 1;

mod place {
    pub const ERROR: usize = 2;
    pub const NEW_ENV: usize = 3;
    pub const NEW_SESSION: usize = 7;
    pub const RUN: usize = 9;
    pub const NEW_OPTIONS: usize = 10;
    pub const THREADS: usize = 24;
    pub const INPUT_NAME: usize = 36;
    pub const OUTPUT_NAME: usize = 37;
    pub const NEW_TENSOR: usize = 49;
    pub const DATA: usize = 51;
    pub const DIM_COUNT: usize = 61;
    pub const DIMS: usize = 62;
    pub const SHAPE: usize = 65;
    pub const CPU: usize = 69;
    pub const FREE_NAME: usize = 76;
    pub const ALLOCATOR: usize = 78;
    pub const DROP_ENV: usize = 92;
    pub const DROP_ERROR: usize = 93;
    pub const DROP_CPU: usize = 94;
    pub const DROP_SESSION: usize = 95;
    pub const DROP_VALUE: usize = 96;
    pub const DROP_SHAPE: usize = 99;
    pub const DROP_OPTIONS: usize = 100;
}

type Handle = *mut c_void;

#[repr(C)]
struct Base {
    api: unsafe extern "system" fn(u32) -> *const *const c_void,
    version: unsafe extern "system" fn() -> *const c_char,
}

unsafe extern "system" {
    fn OrtGetApiBase() -> *const Base;
}

#[cfg(windows)]
fn native(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

#[cfg(not(windows))]
fn native(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().iter().copied().chain(Some(0)).collect()
}

pub struct Net {
    api: *const *const c_void,
    env: Handle,
    options: Handle,
    session: Handle,
    cpu: Handle,
    input: CString,
    output: CString,
}

unsafe impl Send for Net {}

impl Net {
    unsafe fn at<F: Copy>(&self, place: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        unsafe { std::mem::transmute_copy(&*self.api.add(place)) }
    }

    fn check(&self, status: Handle) -> Option<()> {
        if status.is_null() {
            return Some(());
        }
        unsafe {
            let error: unsafe extern "system" fn(Handle) -> *const c_char = self.at(place::ERROR);
            eprintln!("orryn: hearing: {}", CStr::from_ptr(error(status)).to_string_lossy());
        }
        self.drop_with(place::DROP_ERROR, status);
        None
    }

    fn drop_with(&self, place: usize, handle: Handle) {
        if !handle.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(Handle) = self.at(place);
                release(handle);
            }
        }
    }

    fn name(&self, place: usize) -> Option<CString> {
        unsafe {
            let mut allocator = null_mut();
            let get: unsafe extern "system" fn(*mut Handle) -> Handle = self.at(place::ALLOCATOR);
            self.check(get(&mut allocator))?;
            let mut name: *mut c_char = null_mut();
            let get: unsafe extern "system" fn(Handle, usize, Handle, *mut *mut c_char) -> Handle =
                self.at(place);
            self.check(get(self.session, 0, allocator, &mut name))?;
            let kept = CStr::from_ptr(name).to_owned();
            let free: unsafe extern "system" fn(Handle, *mut c_void) -> Handle =
                self.at(place::FREE_NAME);
            self.check(free(allocator, name.cast()))?;
            Some(kept)
        }
    }

    pub fn load(path: &Path, threads: i32) -> Option<Self> {
        let api = unsafe { ((*OrtGetApiBase()).api)(VERSION) };
        if api.is_null() {
            return None;
        }
        let mut net = Self {
            api,
            env: null_mut(),
            options: null_mut(),
            session: null_mut(),
            cpu: null_mut(),
            input: CString::default(),
            output: CString::default(),
        };
        const ERRORS_ONLY: c_int = 3;
        unsafe {
            let new: unsafe extern "system" fn(c_int, *const c_char, *mut Handle) -> Handle =
                net.at(place::NEW_ENV);
            let status = new(ERRORS_ONLY, c"orryn".as_ptr(), &mut net.env);
            net.check(status)?;
            let new: unsafe extern "system" fn(*mut Handle) -> Handle = net.at(place::NEW_OPTIONS);
            let status = new(&mut net.options);
            net.check(status)?;
            let set: unsafe extern "system" fn(Handle, c_int) -> Handle = net.at(place::THREADS);
            net.check(set(net.options, threads))?;
            let path = native(path);
            let new: unsafe extern "system" fn(Handle, *const c_void, Handle, *mut Handle) -> Handle =
                net.at(place::NEW_SESSION);
            let status = new(net.env, path.as_ptr().cast(), net.options, &mut net.session);
            net.check(status)?;
            let new: unsafe extern "system" fn(c_int, c_int, *mut Handle) -> Handle =
                net.at(place::CPU);
            let status = new(1, 0, &mut net.cpu);
            net.check(status)?;
        }
        net.input = net.name(place::INPUT_NAME)?;
        net.output = net.name(place::OUTPUT_NAME)?;
        Some(net)
    }

    pub fn run<T>(&self, samples: &mut [f32], read: impl FnOnce(&[f32], usize) -> T) -> Option<T> {
        let size = [1i64, samples.len() as i64];
        let mut input = null_mut();
        let mut output = null_mut();
        let found = unsafe {
            let new: unsafe extern "system" fn(
                Handle,
                *mut c_void,
                usize,
                *const i64,
                usize,
                c_int,
                *mut Handle,
            ) -> Handle = self.at(place::NEW_TENSOR);
            self.check(new(
                self.cpu,
                samples.as_mut_ptr().cast(),
                size_of_val(samples),
                size.as_ptr(),
                size.len(),
                FLOAT,
                &mut input,
            ))?;
            let run: unsafe extern "system" fn(
                Handle,
                *const c_void,
                *const *const c_char,
                *const Handle,
                usize,
                *const *const c_char,
                usize,
                *mut Handle,
            ) -> Handle = self.at(place::RUN);
            let status = run(
                self.session,
                null(),
                [self.input.as_ptr()].as_ptr(),
                [input].as_ptr(),
                1,
                [self.output.as_ptr()].as_ptr(),
                1,
                &mut output,
            );
            self.check(status).and_then(|()| self.scores(output)).map(|(data, width)| read(data, width))
        };
        self.drop_with(place::DROP_VALUE, output);
        self.drop_with(place::DROP_VALUE, input);
        found
    }

    unsafe fn scores<'a>(&self, value: Handle) -> Option<(&'a [f32], usize)> {
        let mut shape = null_mut();
        let mut count = 0usize;
        let mut dims = [0i64; 4];
        let mut data: *mut c_void = null_mut();
        unsafe {
            let get: unsafe extern "system" fn(Handle, *mut Handle) -> Handle = self.at(place::SHAPE);
            self.check(get(value, &mut shape))?;
            let get: unsafe extern "system" fn(Handle, *mut usize) -> Handle =
                self.at(place::DIM_COUNT);
            let known = self.check(get(shape, &mut count)).filter(|()| count == 3);
            let get: unsafe extern "system" fn(Handle, *mut i64, usize) -> Handle =
                self.at(place::DIMS);
            let known = known.and_then(|()| self.check(get(shape, dims.as_mut_ptr(), count)));
            self.drop_with(place::DROP_SHAPE, shape);
            known?;
            let get: unsafe extern "system" fn(Handle, *mut *mut c_void) -> Handle =
                self.at(place::DATA);
            self.check(get(value, &mut data))?;
            let [_, rows, width, _] = dims.map(|size| usize::try_from(size).unwrap_or(0));
            (!data.is_null())
                .then(|| (std::slice::from_raw_parts(data.cast::<f32>(), rows * width), width))
        }
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        self.drop_with(place::DROP_CPU, self.cpu);
        self.drop_with(place::DROP_SESSION, self.session);
        self.drop_with(place::DROP_OPTIONS, self.options);
        self.drop_with(place::DROP_ENV, self.env);
    }
}
