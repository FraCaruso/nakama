// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Chiamate di sistema minime (POSIX) per:
//  - elencare le interfacce di rete (getifaddrs)
//  - aprire una connessione TCP legata a una specifica interfaccia
//    (macOS: IP_BOUND_IF / IPV6_BOUND_IF; Linux: SO_BINDTODEVICE o bind sull'IP sorgente)
//
// Tutto il codice `unsafe` del progetto vive qui ed è racchiuso in funzioni sicure.

#![allow(non_camel_case_types)]

use std::ffi::{CStr, CString};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::os::unix::io::FromRawFd;
use std::time::Duration;

type socklen_t = u32;

#[cfg(target_os = "macos")]
mod consts {
    use std::os::raw::c_int;
    pub const AF_INET: c_int = 2;
    pub const AF_INET6: c_int = 30;
    pub const SOCK_STREAM: c_int = 1;
    pub const SOCK_FLAGS: c_int = 0;
    pub const IPPROTO_IP: c_int = 0;
    pub const IPPROTO_IPV6: c_int = 41;
    pub const IP_BOUND_IF: c_int = 25;
    pub const IPV6_BOUND_IF: c_int = 125;
    pub const SOL_SOCKET: c_int = 0xffff;
    pub const SO_ERROR: c_int = 0x1007;
    pub const SO_NOSIGPIPE: c_int = 0x1022;
    pub const F_SETFD: c_int = 2;
    pub const FD_CLOEXEC: c_int = 1;
    pub const F_GETFL: c_int = 3;
    pub const F_SETFL: c_int = 4;
    pub const O_NONBLOCK: c_int = 0x4;
    pub const EINPROGRESS: i32 = 36;
}

#[cfg(target_os = "linux")]
mod consts {
    use std::os::raw::c_int;
    pub const AF_INET: c_int = 2;
    pub const AF_INET6: c_int = 10;
    pub const SOCK_STREAM: c_int = 1;
    pub const SOCK_FLAGS: c_int = 0o2000000; // SOCK_CLOEXEC
    pub const SOL_SOCKET: c_int = 1;
    pub const SO_ERROR: c_int = 4;
    pub const SO_BINDTODEVICE: c_int = 25;
    pub const F_GETFL: c_int = 3;
    pub const F_SETFL: c_int = 4;
    pub const O_NONBLOCK: c_int = 0o4000;
    pub const EINPROGRESS: i32 = 115;
    pub const EPERM: i32 = 1;
}

use consts::*;

pub const IFF_UP: u32 = 0x1;
pub const IFF_LOOPBACK: u32 = 0x8;
pub const IFF_RUNNING: u32 = 0x40;
const POLLOUT: i16 = 0x4;

#[cfg(target_os = "macos")]
type nfds_t = c_uint;
#[cfg(target_os = "linux")]
type nfds_t = u64;

#[repr(C)]
struct sockaddr {
    #[cfg(target_os = "macos")]
    sa_len: u8,
    #[cfg(target_os = "macos")]
    sa_family: u8,
    #[cfg(target_os = "linux")]
    sa_family: u16,
    sa_data: [u8; 14],
}

#[repr(C)]
#[derive(Default)]
struct sockaddr_in {
    #[cfg(target_os = "macos")]
    sin_len: u8,
    #[cfg(target_os = "macos")]
    sin_family: u8,
    #[cfg(target_os = "linux")]
    sin_family: u16,
    sin_port: u16,
    sin_addr: [u8; 4],
    sin_zero: [u8; 8],
}

#[repr(C)]
#[derive(Default)]
struct sockaddr_in6 {
    #[cfg(target_os = "macos")]
    sin6_len: u8,
    #[cfg(target_os = "macos")]
    sin6_family: u8,
    #[cfg(target_os = "linux")]
    sin6_family: u16,
    sin6_port: u16,
    sin6_flowinfo: u32,
    sin6_addr: [u8; 16],
    sin6_scope_id: u32,
}

#[repr(C)]
struct ifaddrs {
    ifa_next: *mut ifaddrs,
    ifa_name: *mut c_char,
    ifa_flags: c_uint,
    ifa_addr: *mut sockaddr,
    ifa_netmask: *mut sockaddr,
    ifa_dstaddr: *mut sockaddr,
    ifa_data: *mut c_void,
}

#[repr(C)]
struct pollfd {
    fd: c_int,
    events: i16,
    revents: i16,
}

extern "C" {
    fn getifaddrs(ifap: *mut *mut ifaddrs) -> c_int;
    fn freeifaddrs(ifa: *mut ifaddrs);
    fn socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int;
    fn setsockopt(
        fd: c_int,
        level: c_int,
        name: c_int,
        value: *const c_void,
        len: socklen_t,
    ) -> c_int;
    fn getsockopt(
        fd: c_int,
        level: c_int,
        name: c_int,
        value: *mut c_void,
        len: *mut socklen_t,
    ) -> c_int;
    fn connect(fd: c_int, addr: *const sockaddr, len: socklen_t) -> c_int;
    #[cfg(target_os = "linux")]
    fn bind(fd: c_int, addr: *const sockaddr, len: socklen_t) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn poll(fds: *mut pollfd, nfds: nfds_t, timeout: c_int) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn if_nametoindex(name: *const c_char) -> c_uint;
}

// Le costanti di offset sopra devono corrispondere alle strutture C.
const _: () = assert!(std::mem::size_of::<sockaddr_in>() == 16);
const _: () = assert!(std::mem::size_of::<sockaddr_in6>() == 28);
const _: () = assert!(std::mem::offset_of!(sockaddr_in, sin_addr) == SIN_ADDR_OFFSET);
const _: () = assert!(std::mem::offset_of!(sockaddr_in6, sin6_addr) == SIN6_ADDR_OFFSET);

/// Un indirizzo letto da getifaddrs.
#[derive(Debug, Clone)]
pub struct RawAddr {
    pub name: String,
    pub flags: u32,
    pub addr: IpAddr,
    pub netmask: Option<IpAddr>,
}

/// Byte leggibili in modo sicuro dalla struttura puntata (su macOS lo dice `sa_len`, che per le
/// maschere di rete restituite da getifaddrs può essere più corto della struttura completa).
#[cfg(target_os = "macos")]
fn sockaddr_len(sa: *const sockaddr, full: usize) -> usize {
    // SAFETY: sa_len è il primo byte di ogni sockaddr BSD; il chiamante garantisce sa non nullo.
    (unsafe { (*sa).sa_len } as usize).min(full)
}

#[cfg(target_os = "linux")]
fn sockaddr_len(_sa: *const sockaddr, full: usize) -> usize {
    full
}

/// Copia fino a N byte dell'indirizzo che inizia a `offset`, completando con zeri ciò che manca.
fn read_addr_bytes<const N: usize>(sa: *const sockaddr, offset: usize, full: usize) -> [u8; N] {
    let avail = sockaddr_len(sa, full).saturating_sub(offset).min(N);
    let mut out = [0u8; N];
    // SAFETY: leggiamo solo `avail` byte, entro la lunghezza dichiarata della struttura.
    unsafe {
        std::ptr::copy_nonoverlapping((sa as *const u8).add(offset), out.as_mut_ptr(), avail);
    }
    out
}

const SIN_ADDR_OFFSET: usize = 4;
const SIN6_ADDR_OFFSET: usize = 8;

fn read_sockaddr(sa: *const sockaddr) -> Option<IpAddr> {
    if sa.is_null() {
        return None;
    }
    // SAFETY: getifaddrs restituisce puntatori validi fino a freeifaddrs; leggiamo la famiglia,
    // poi solo i byte dell'indirizzo entro la lunghezza dichiarata.
    let family = unsafe { (*sa).sa_family } as c_int;
    if family == AF_INET {
        if sockaddr_len(sa, 16) < SIN_ADDR_OFFSET + 4 {
            return None;
        }
        Some(IpAddr::V4(Ipv4Addr::from(read_addr_bytes::<4>(
            sa,
            SIN_ADDR_OFFSET,
            16,
        ))))
    } else if family == AF_INET6 {
        if sockaddr_len(sa, 28) < SIN6_ADDR_OFFSET + 16 {
            return None;
        }
        Some(IpAddr::V6(Ipv6Addr::from(read_addr_bytes::<16>(
            sa,
            SIN6_ADDR_OFFSET,
            28,
        ))))
    } else {
        None
    }
}

/// Maschera IPv4: su macOS può avere famiglia 0 e lunghezza ridotta; i byte mancanti valgono 0.
fn read_netmask_v4(sa: *const sockaddr) -> Option<Ipv4Addr> {
    if sa.is_null() {
        return None;
    }
    // SAFETY: come sopra; leggiamo al massimo la lunghezza dichiarata.
    let family = unsafe { (*sa).sa_family } as c_int;
    if family != AF_INET && !(cfg!(target_os = "macos") && family == 0) {
        return None;
    }
    Some(Ipv4Addr::from(read_addr_bytes::<4>(
        sa,
        SIN_ADDR_OFFSET,
        16,
    )))
}

/// Elenca tutti gli indirizzi IP delle interfacce del sistema.
pub fn interface_addresses() -> io::Result<Vec<RawAddr>> {
    let mut head: *mut ifaddrs = std::ptr::null_mut();
    // SAFETY: passiamo un puntatore valido; in caso di successo liberiamo con freeifaddrs.
    if unsafe { getifaddrs(&mut head) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut out = Vec::new();
    let mut cur = head;
    while !cur.is_null() {
        // SAFETY: `cur` appartiene alla lista restituita da getifaddrs, ancora valida.
        let ifa = unsafe { &*cur };
        if !ifa.ifa_name.is_null() {
            if let Some(addr) = read_sockaddr(ifa.ifa_addr) {
                // SAFETY: ifa_name è una stringa C terminata da zero.
                let name = unsafe { CStr::from_ptr(ifa.ifa_name) }
                    .to_string_lossy()
                    .into_owned();
                let netmask = match addr {
                    IpAddr::V4(_) => read_netmask_v4(ifa.ifa_netmask).map(IpAddr::V4),
                    IpAddr::V6(_) => None,
                };
                out.push(RawAddr {
                    name,
                    flags: ifa.ifa_flags,
                    addr,
                    netmask,
                });
            }
        }
        cur = ifa.ifa_next;
    }
    // SAFETY: `head` proviene da getifaddrs e non è più usato dopo questa chiamata.
    unsafe { freeifaddrs(head) };
    Ok(out)
}

/// Indice numerico dell'interfaccia (0 se non esiste).
pub fn interface_index(name: &str) -> u32 {
    match CString::new(name) {
        // SAFETY: stringa C valida per tutta la chiamata.
        Ok(c) => unsafe { if_nametoindex(c.as_ptr()) },
        Err(_) => 0,
    }
}

/// Chiude il descrittore se non viene "rilasciato" (in caso di errore a metà strada).
struct FdGuard(c_int);
impl FdGuard {
    fn release(mut self) -> c_int {
        let fd = self.0;
        self.0 = -1;
        fd
    }
}
impl Drop for FdGuard {
    fn drop(&mut self) {
        if self.0 >= 0 {
            // SAFETY: il descrittore è nostro e non è stato ceduto.
            unsafe { close(self.0) };
        }
    }
}

fn check(r: c_int) -> io::Result<c_int> {
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

#[cfg(target_os = "macos")]
fn set_opt<T>(fd: c_int, level: c_int, name: c_int, value: &T) -> io::Result<()> {
    // SAFETY: `value` è un riferimento valido di dimensione size_of::<T>().
    check(unsafe {
        setsockopt(
            fd,
            level,
            name,
            value as *const T as *const c_void,
            std::mem::size_of::<T>() as socklen_t,
        )
    })
    .map(|_| ())
}

fn set_nonblocking(fd: c_int, on: bool) -> io::Result<()> {
    // SAFETY: fcntl su un descrittore valido con comandi standard.
    let flags = check(unsafe { fcntl(fd, F_GETFL) })?;
    let flags = if on {
        flags | O_NONBLOCK
    } else {
        flags & !O_NONBLOCK
    };
    check(unsafe { fcntl(fd, F_SETFL, flags) }).map(|_| ())
}

/// Esegue `f` con un puntatore a sockaddr costruito da `addr`.
fn with_sockaddr<R>(addr: &SocketAddr, f: impl FnOnce(*const sockaddr, socklen_t) -> R) -> R {
    match addr {
        SocketAddr::V4(a) => {
            let sin = sockaddr_in {
                #[cfg(target_os = "macos")]
                sin_len: std::mem::size_of::<sockaddr_in>() as u8,
                sin_family: AF_INET as _,
                sin_port: a.port().to_be(),
                sin_addr: a.ip().octets(),
                ..Default::default()
            };
            f(
                &sin as *const sockaddr_in as *const sockaddr,
                std::mem::size_of::<sockaddr_in>() as socklen_t,
            )
        }
        SocketAddr::V6(a) => {
            let sin6 = sockaddr_in6 {
                #[cfg(target_os = "macos")]
                sin6_len: std::mem::size_of::<sockaddr_in6>() as u8,
                sin6_family: AF_INET6 as _,
                sin6_port: a.port().to_be(),
                sin6_flowinfo: a.flowinfo(),
                sin6_addr: a.ip().octets(),
                sin6_scope_id: a.scope_id(),
            };
            f(
                &sin6 as *const sockaddr_in6 as *const sockaddr,
                std::mem::size_of::<sockaddr_in6>() as socklen_t,
            )
        }
    }
}

/// Dove legare la connessione in uscita.
#[derive(Debug, Clone)]
pub struct BindTarget {
    pub name: String,
    pub index: u32,
    pub ipv4: Option<Ipv4Addr>,
    pub ipv6: Option<Ipv6Addr>,
}

#[cfg(target_os = "macos")]
fn bind_to_interface(fd: c_int, target: &BindTarget, v4: bool) -> io::Result<()> {
    let idx: c_uint = if target.index != 0 {
        target.index
    } else {
        interface_index(&target.name)
    };
    if idx == 0 {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("interfaccia {} non trovata", target.name),
        ));
    }
    if v4 {
        set_opt(fd, IPPROTO_IP, IP_BOUND_IF, &idx)
    } else {
        set_opt(fd, IPPROTO_IPV6, IPV6_BOUND_IF, &idx)
    }
}

#[cfg(target_os = "linux")]
fn bind_to_interface(fd: c_int, target: &BindTarget, v4: bool) -> io::Result<()> {
    let name = CString::new(target.name.as_str())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "nome interfaccia non valido"))?;
    let bytes = name.as_bytes_with_nul();
    // SAFETY: buffer valido per tutta la chiamata, lunghezza esatta.
    let r = unsafe {
        setsockopt(
            fd,
            SOL_SOCKET,
            SO_BINDTODEVICE,
            bytes.as_ptr() as *const c_void,
            bytes.len() as socklen_t,
        )
    };
    if r == 0 {
        return Ok(());
    }
    let err = io::Error::last_os_error();
    if err.raw_os_error() != Some(EPERM) {
        return Err(err);
    }
    // Senza privilegi: ripiego sul bind dell'IP sorgente (serve il policy routing per l'uscita).
    let src: SocketAddr = if v4 {
        SocketAddr::new(
            IpAddr::V4(target.ipv4.ok_or_else(|| {
                io::Error::new(io::ErrorKind::AddrNotAvailable, "linea senza IPv4")
            })?),
            0,
        )
    } else {
        SocketAddr::new(
            IpAddr::V6(target.ipv6.ok_or_else(|| {
                io::Error::new(io::ErrorKind::AddrNotAvailable, "linea senza IPv6")
            })?),
            0,
        )
    };
    // SAFETY: puntatore e lunghezza validi forniti da with_sockaddr.
    with_sockaddr(&src, |sa, len| check(unsafe { bind(fd, sa, len) })).map(|_| ())
}

#[cfg(target_os = "macos")]
fn platform_setup(fd: c_int) -> io::Result<()> {
    // SAFETY: fcntl standard su descrittore valido.
    check(unsafe { fcntl(fd, F_SETFD, FD_CLOEXEC) })?;
    let one: c_int = 1;
    set_opt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one)
}

#[cfg(target_os = "linux")]
fn platform_setup(_fd: c_int) -> io::Result<()> {
    Ok(())
}

/// Apre una connessione TCP verso `addr` uscendo dall'interfaccia `target`, con timeout.
pub fn connect_via(
    target: &BindTarget,
    addr: SocketAddr,
    timeout: Duration,
) -> io::Result<TcpStream> {
    let v4 = addr.is_ipv4();
    let domain = if v4 { AF_INET } else { AF_INET6 };
    // SAFETY: socket() non ha precondizioni; il risultato è controllato subito.
    let fd = check(unsafe { socket(domain, SOCK_STREAM | SOCK_FLAGS, 0) })?;
    let guard = FdGuard(fd);
    platform_setup(fd)?;
    bind_to_interface(fd, target, v4)?;
    set_nonblocking(fd, true)?;

    // SAFETY: puntatore e lunghezza validi forniti da with_sockaddr.
    let r = with_sockaddr(&addr, |sa, len| unsafe { connect(fd, sa, len) });
    if r != 0 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(EINPROGRESS) {
            return Err(err);
        }
        let ms = timeout.as_millis().clamp(1, i32::MAX as u128) as c_int;
        loop {
            let mut p = pollfd {
                fd,
                events: POLLOUT,
                revents: 0,
            };
            // SAFETY: un solo pollfd valido sullo stack.
            let n = unsafe { poll(&mut p, 1, ms) };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "connessione scaduta",
                ));
            }
            break;
        }
        let mut so_err: c_int = 0;
        let mut len = std::mem::size_of::<c_int>() as socklen_t;
        // SAFETY: buffer intero valido con la sua lunghezza.
        check(unsafe {
            getsockopt(
                fd,
                SOL_SOCKET,
                SO_ERROR,
                &mut so_err as *mut c_int as *mut c_void,
                &mut len,
            )
        })?;
        if so_err != 0 {
            return Err(io::Error::from_raw_os_error(so_err));
        }
    }
    set_nonblocking(fd, false)?;
    let fd = guard.release();
    // SAFETY: il descrittore è un socket TCP connesso di nostra proprietà; TcpStream lo chiuderà.
    Ok(unsafe { TcpStream::from_raw_fd(fd) })
}
