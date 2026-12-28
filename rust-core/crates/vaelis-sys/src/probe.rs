use socket2::{Domain, Socket, Type};
use std::{net::SocketAddr, time::Duration};
use vaelis_model::{Error, Result};

/// Physical default route for one dispatch wave. Never fall back to an unbound
/// connect if the selected interface disappears or binding is denied.
#[derive(Clone, PartialEq, Eq)]
pub struct ProbeInterface {
    index: u32,
    name: String,
}

impl ProbeInterface {
    pub fn current() -> Result<Self> {
        let index = physical_index()?;
        Ok(Self {
            index,
            name: name(index)?,
        })
    }

    /// Never ask the OS stub to resolve a target under TUN. A configured
    /// loopback stub is not a physical DNS server and must fail closed.
    pub fn dns_server(&self) -> Result<std::net::IpAddr> {
        #[cfg(windows)]
        {
            crate::os::adapter_dns(self.index)
        }
        #[cfg(target_os = "linux")]
        {
            let config = std::fs::read_to_string("/etc/resolv.conf").map_err(|_| Error::Network)?;
            config
                .lines()
                .find_map(|line| {
                    let mut fields = line.split_whitespace();
                    if fields.next()? != "nameserver" {
                        return None;
                    }
                    fields.next()?.parse().ok()
                })
                .ok_or(Error::Network)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            Err(Error::Unsupported)
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn connect(&self, addr: SocketAddr, timeout: Duration) -> Result<()> {
        let addr = canonical(addr);
        if name(self.index)? != self.name {
            return Err(Error::Network);
        }
        let socket = Socket::new(Domain::for_address(addr), Type::STREAM, None)
            .map_err(|_| Error::Network)?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawSocket;
            use windows_sys::Win32::Networking::WinSock::setsockopt;
            let (level, option, value) = unicast_option(self.index, addr.is_ipv4());
            // SAFETY: socket owns a live Winsock handle and value is a DWORD
            // borrowed for this call. Only IPv4 requires network byte order.
            if unsafe {
                setsockopt(
                    socket.as_raw_socket() as _,
                    level,
                    option,
                    (&raw const value).cast(),
                    4,
                )
            } != 0
            {
                return Err(Error::Network);
            }
        }
        #[cfg(target_os = "linux")]
        socket
            .bind_device(Some(self.name.as_bytes()))
            .map_err(|_| Error::Network)?;
        socket
            .connect_timeout(&addr.into(), timeout)
            .map_err(|_| Error::Network)
    }
}

#[cfg(windows)]
fn unicast_option(index: u32, ipv4: bool) -> (i32, i32, u32) {
    use windows_sys::Win32::Networking::WinSock::{
        IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF,
    };
    if ipv4 {
        (IPPROTO_IP, IP_UNICAST_IF, index.to_be())
    } else {
        (IPPROTO_IPV6, IPV6_UNICAST_IF, index)
    }
}

#[cfg(windows)]
#[test]
fn unicast_index_order_depends_on_family() {
    assert_eq!(unicast_option(7, true).2.to_ne_bytes(), [0, 0, 0, 7]);
    assert_eq!(unicast_option(7, false).2, 7);
}

#[cfg(windows)]
fn name(index: u32) -> Result<String> {
    use windows_sys::Win32::NetworkManagement::{IpHelper::*, Ndis::NET_LUID_LH};
    let mut luid = NET_LUID_LH::default();
    let mut alias = [0u16; 257];
    // SAFETY: both output buffers are initialized, alias length is in WCHARs.
    unsafe {
        if ConvertInterfaceIndexToLuid(index, &mut luid) != 0
            || ConvertInterfaceLuidToAlias(&luid, alias.as_mut_ptr(), alias.len()) != 0
        {
            return Err(Error::Network);
        }
    }
    let end = alias
        .iter()
        .position(|&c| c == 0)
        .filter(|&n| n > 0)
        .ok_or(Error::Network)?;
    String::from_utf16(&alias[..end]).map_err(|_| Error::Network)
}

#[cfg(target_os = "linux")]
fn name(index: u32) -> Result<String> {
    let mut buf = [0u8; libc::IF_NAMESIZE];
    // SAFETY: if_indextoname requires IF_NAMESIZE writable bytes.
    if unsafe { libc::if_indextoname(index, buf.as_mut_ptr().cast()) }.is_null() {
        return Err(Error::Network);
    }
    std::ffi::CStr::from_bytes_until_nul(&buf)
        .ok()
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or(Error::Network)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn name(_: u32) -> Result<String> {
    Err(Error::Unsupported)
}

fn canonical(addr: SocketAddr) -> SocketAddr {
    match addr {
        SocketAddr::V6(v6) if v6.ip().to_ipv4_mapped().is_some() => {
            SocketAddr::new(addr.ip().to_canonical(), addr.port())
        }
        _ => addr,
    }
}

#[test]
fn mapped_destinations_use_ipv4_sockets() {
    let addr = SocketAddr::new(
        std::net::Ipv4Addr::new(203, 0, 113, 8)
            .to_ipv6_mapped()
            .into(),
        443,
    );
    let dst = canonical(addr);
    assert_eq!(dst, "203.0.113.8:443".parse().unwrap());
    assert_eq!(Domain::for_address(dst), Domain::IPV4);
}

#[derive(Clone, Copy)]
struct RouteCandidate {
    index: u32,
    metric: u64,
    physical: bool,
    up: bool,
}

fn select(routes: impl IntoIterator<Item = RouteCandidate>) -> Result<u32> {
    routes
        .into_iter()
        .filter(|r| r.index != 0 && r.physical && r.up)
        .min_by_key(|r| (r.metric, r.index))
        .map(|r| r.index)
        .ok_or(Error::Network)
}

#[test]
fn route_handoff_excludes_tun_and_fails_closed() {
    let lan = RouteCandidate {
        index: 1,
        metric: 10,
        physical: true,
        up: true,
    };
    let wifi = RouteCandidate {
        index: 2,
        metric: 20,
        ..lan
    };
    let tun = RouteCandidate {
        index: 3,
        metric: 0,
        physical: false,
        ..lan
    };
    assert_eq!(select([tun, lan, wifi]), Ok(1));
    let down = RouteCandidate { up: false, ..lan };
    assert_eq!(select([tun, down, wifi]), Ok(2));
    assert_eq!(select([tun, down]), Err(Error::Network));
}

#[cfg(windows)]
fn physical_index() -> Result<u32> {
    use windows_sys::Win32::{
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Networking::WinSock::{AF_INET, AF_INET6},
    };
    for family in [AF_INET, AF_INET6] {
        let mut table = std::ptr::null_mut();
        // SAFETY: IP Helper supplies the variable-length table and entry count
        // on success. All references expire before FreeMibTable below.
        if unsafe { GetIpForwardTable2(family, &mut table) } != 0 || table.is_null() {
            continue;
        }
        // SAFETY: Table is the first element of NumEntries contiguous rows.
        let rows = unsafe {
            std::slice::from_raw_parts(
                (&raw const (*table).Table).cast::<MIB_IPFORWARD_ROW2>(),
                (*table).NumEntries as usize,
            )
        };
        let best = select(
            rows.iter()
                .filter(|r| {
                    r.DestinationPrefix.PrefixLength == 0 && !r.Loopback && r.ValidLifetime != 0
                })
                .filter_map(|r| {
                    let mut iface = MIB_IF_ROW2 {
                        InterfaceLuid: r.InterfaceLuid,
                        ..Default::default()
                    };
                    let mut ip = MIB_IPINTERFACE_ROW {
                        Family: family,
                        InterfaceLuid: r.InterfaceLuid,
                        ..Default::default()
                    };
                    // SAFETY: stack-allocated output rows initialized with the route LUID and family.
                    if unsafe { GetIfEntry2(&mut iface) != 0 || GetIpInterfaceEntry(&mut ip) != 0 }
                    {
                        return None;
                    }
                    Some(RouteCandidate {
                        index: r.InterfaceIndex,
                        metric: u64::from(r.Metric) + u64::from(ip.Metric),
                        // HardwareInterface is bit 0. Exclude software VPN and tunnel adapters.
                        physical: iface.InterfaceAndOperStatusFlags._bitfield & 1 != 0
                            && !matches!(iface.Type, 24 | 53 | 131),
                        up: iface.OperStatus == IfOperStatusUp && ip.Connected,
                    })
                }),
        );
        // SAFETY: released once with the allocator paired with GetIpForwardTable2.
        unsafe {
            FreeMibTable(table.cast());
        }
        if best.is_ok() {
            return best;
        }
    }
    Err(Error::Network)
}

#[cfg(target_os = "linux")]
fn physical_index() -> Result<u32> {
    let routes = std::fs::read_to_string("/proc/net/route").map_err(|_| Error::Network)?;
    select(routes.lines().skip(1).filter_map(|line| {
        let cols: Vec<_> = line.split_whitespace().collect();
        if cols.len() < 8 || cols[1] != "00000000" || cols[7] != "00000000" {
            return None;
        }
        let path = std::path::Path::new("/sys/class/net").join(cols[0]);
        Some(RouteCandidate {
            index: std::fs::read_to_string(path.join("ifindex"))
                .ok()?
                .trim()
                .parse()
                .ok()?,
            metric: cols[6].parse().ok()?,
            physical: path.join("device").exists(),
            up: u32::from_str_radix(cols[3], 16).ok()? & 1 != 0
                && std::fs::read_to_string(path.join("carrier")).ok()?.trim() == "1",
        })
    }))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn physical_index() -> Result<u32> {
    Err(Error::Unsupported)
}
