use super::*;
use std::{
    collections::HashMap,
    io::{BufReader, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender, TrySendError},
    },
    thread,
};
use zeroize::Zeroizing;

const MAX_PEERS: usize = 4;

enum Incoming {
    Primary(Result<Option<Request>>),
    PeerConnect { id: u64, out: SyncSender<Frame> },
    PeerRequest { id: u64, req: Request },
    PeerDisconnect { id: u64 },
}

struct PeerState {
    out: SyncSender<Frame>,
    session: ipc::Session,
    topics: Vec<Topic>,
    seq: u64,
}

struct EndpointGuard(Option<StateDir>);
impl Drop for EndpointGuard {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            dir.remove_endpoint();
        }
    }
}

fn ct_eq_32(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_encode_32(bytes: &[u8; 32]) -> Zeroizing<String> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = Zeroizing::new(String::with_capacity(64));
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn start_attach_listener(
    dir: &StateDir,
    tx: SyncSender<Incoming>,
    shutdown: Arc<AtomicBool>,
) -> EndpointGuard {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
        return EndpointGuard(None);
    };
    let Ok(addr) = listener.local_addr() else {
        return EndpointGuard(None);
    };
    let mut raw_token = Zeroizing::new([0u8; 32]);
    if getrandom::fill(&mut *raw_token).is_err() {
        return EndpointGuard(None);
    }
    let hex_token = hex_encode_32(&raw_token);
    let payload = Zeroizing::new(format!(
        r#"{{"port":{},"token":"{}"}}"#,
        addr.port(),
        *hex_token
    ));
    if dir.write_endpoint(payload.as_bytes()).is_err() {
        return EndpointGuard(None);
    }
    let guard = EndpointGuard(Some(dir.clone()));
    let token = Arc::new(raw_token);
    let active_peers = Arc::new(AtomicUsize::new(0));
    let next_peer = Arc::new(AtomicU64::new(1));

    let _ = thread::Builder::new()
        .name("ipc-attach-accept".into())
        .spawn(move || {
            for stream in listener.incoming() {
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = stream else {
                    continue;
                };
                if active_peers.load(Ordering::Acquire) >= MAX_PEERS {
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                }
                let peer_id = next_peer.fetch_add(1, Ordering::Relaxed);
                let token = token.clone();
                let tx = tx.clone();
                let active_peers = active_peers.clone();
                let shutdown = shutdown.clone();
                let _ = thread::Builder::new()
                    .name(format!("ipc-peer-{peer_id}"))
                    .spawn(move || {
                        handle_peer(peer_id, stream, &token, tx, active_peers, shutdown);
                    });
            }
        });
    guard
}

fn handle_peer(
    peer_id: u64,
    mut stream: TcpStream,
    expected_token: &[u8; 32],
    tx: SyncSender<Incoming>,
    active_peers: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
) {
    loop {
        let cur = active_peers.load(Ordering::Acquire);
        if cur >= MAX_PEERS {
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
        if active_peers
            .compare_exchange(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            break;
        }
    }
    struct CounterGuard(Arc<AtomicUsize>);
    impl Drop for CounterGuard {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::AcqRel);
        }
    }
    let _counter = CounterGuard(active_peers);

    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut preamble = Zeroizing::new([0u8; 40]);
    if stream.read_exact(&mut *preamble).is_err() {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    let mut provided = Zeroizing::new([0u8; 32]);
    provided.copy_from_slice(&preamble[8..]);
    if &preamble[..8] != ipc::ATTACH_MAGIC || !ct_eq_32(&provided, expected_token) {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    if stream
        .write_all(ipc::ATTACH_ACK)
        .and_then(|()| stream.flush())
        .is_err()
    {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let Ok(mut writer_stream) = stream.try_clone() else {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    };
    let (peer_out, peer_rx) = mpsc::sync_channel::<Frame>(192);
    if tx
        .send(Incoming::PeerConnect {
            id: peer_id,
            out: peer_out,
        })
        .is_err()
    {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    let writer_handle = thread::Builder::new()
        .name(format!("ipc-peer-out-{peer_id}"))
        .spawn(move || {
            for frame in peer_rx {
                let res = match ipc::write(&mut writer_stream, &frame) {
                    Err(Error::LimitExceeded) if matches!(frame, Frame::Response { .. }) => {
                        let Frame::Response { id, .. } = frame else {
                            break;
                        };
                        ipc::write(
                            &mut writer_stream,
                            &Frame::Error {
                                id,
                                code: Error::LimitExceeded,
                            },
                        )
                    }
                    other => other,
                };
                if res.is_err() {
                    break;
                }
            }
            let _ = writer_stream.shutdown(Shutdown::Both);
        });

    let mut reader = BufReader::with_capacity(8192, stream);
    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        match ipc::read::<Request>(&mut reader) {
            Ok(Some(req)) => {
                if tx.send(Incoming::PeerRequest { id: peer_id, req }).is_err() {
                    break;
                }
            }
            _ => break,
        }
    }
    let _ = tx.send(Incoming::PeerDisconnect { id: peer_id });
    if let Ok(h) = writer_handle {
        let _ = h.join();
    }
}

/// One in-flight request plus one buffered request. Replies, test results and
/// completion events are reliable. A reader that stops consuming data cannot
/// leave an unbounded queue or an unmonitored system proxy behind.
pub fn serve(
    mut service: Service,
    input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel::<Incoming>(16);
    let (out, writer) = mpsc::sync_channel::<Frame>(4);
    let (done, finished) = mpsc::sync_channel(1);
    let flag = service.disconnected.clone();
    let primary_tx = tx.clone();
    thread::Builder::new()
        .name("ui-input".into())
        .spawn(move || {
            let mut input = BufReader::with_capacity(8192, input);
            loop {
                let request = ipc::read::<Request>(&mut input);
                let stop = !matches!(request, Ok(Some(_)));
                if stop {
                    flag.store(true, Ordering::Release);
                }
                if primary_tx.send(Incoming::Primary(request)).is_err() || stop {
                    break;
                }
            }
        })
        .map_err(|_| Error::Io)?;
    let flag = service.disconnected.clone();
    thread::Builder::new()
        .name("ui-output".into())
        .spawn(move || {
            let mut output = output;
            let result =
                writer
                    .into_iter()
                    .try_for_each(|frame| match ipc::write(&mut output, &frame) {
                        Err(Error::LimitExceeded) if matches!(frame, Frame::Response { .. }) => {
                            let Frame::Response { id, .. } = frame else {
                                return Err(Error::Internal);
                            };
                            ipc::write(
                                &mut output,
                                &Frame::Error {
                                    id,
                                    code: Error::LimitExceeded,
                                },
                            )
                        }
                        other => other,
                    });
            flag.store(true, Ordering::Release);
            let _ = done.send(result);
        })
        .map_err(|_| Error::Io)?;

    let attach_shutdown = Arc::new(AtomicBool::new(false));
    let _endpoint = start_attach_listener(&service.dir, tx.clone(), attach_shutdown.clone());
    drop(tx);

    let mut peers: HashMap<u64, PeerState> = HashMap::new();
    let mut seq = 0u64;
    let result = (|| {
        while !service.closing {
            if let Ok(res) = finished.try_recv() {
                return res.and(Err(Error::Io));
            }
            match rx.recv_timeout(service.delay()) {
                Ok(Incoming::Primary(Ok(Some(request)))) => {
                    let response = service.request(request);
                    send_frame(&out, response)?;
                }
                Ok(Incoming::Primary(Err(e))) => return Err(e),
                Ok(Incoming::Primary(Ok(None))) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Incoming::PeerConnect { id, out: peer_out }) => {
                    peers.insert(
                        id,
                        PeerState {
                            out: peer_out,
                            session: ipc::Session::default(),
                            topics: Vec::new(),
                            seq: 0,
                        },
                    );
                    service.set_has_peers(true);
                }
                Ok(Incoming::PeerDisconnect { id }) => {
                    peers.remove(&id);
                    service.set_has_peers(!peers.is_empty());
                }
                Ok(Incoming::PeerRequest { id, req }) => {
                    if let Some(peer) = peers.get_mut(&id) {
                        let (response, replay) =
                            service.peer_request(&mut peer.session, &mut peer.topics, req);
                        let mut alive = send_peer_frame(&peer.out, response);
                        if alive {
                            for ev in replay {
                                if !send_peer_event(&peer.out, ev, &mut peer.seq) {
                                    alive = false;
                                    break;
                                }
                            }
                        }
                        if !alive {
                            peers.remove(&id);
                            service.set_has_peers(!peers.is_empty());
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => (),
            }
            service.tick();
            for event in service.take_events() {
                send_event(&out, event, &mut seq)?;
            }
            if !peers.is_empty() {
                let broadcast = service.take_broadcast();
                if !broadcast.is_empty() {
                    let mut dead = Vec::new();
                    for (&pid, peer) in &mut peers {
                        for event in &broadcast {
                            if peer.topics.contains(&event.topic())
                                && !send_peer_event(&peer.out, event.clone(), &mut peer.seq)
                            {
                                dead.push(pid);
                                break;
                            }
                        }
                    }
                    for pid in dead {
                        peers.remove(&pid);
                    }
                    service.set_has_peers(!peers.is_empty());
                }
            }
        }
        Ok(())
    })();
    attach_shutdown.store(true, Ordering::Release);
    peers.clear();
    let stopped = service.shutdown();
    drop(_endpoint);
    drop(out);
    drop(rx);
    result?;
    finished
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| Error::Timeout)??;
    stopped
}

fn send_peer_frame(tx: &SyncSender<Frame>, mut frame: Frame) -> bool {
    let start = Instant::now();
    loop {
        match tx.try_send(frame) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(pending)) => {
                if start.elapsed() >= Duration::from_millis(50) {
                    return false;
                }
                frame = pending;
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

fn send_peer_event(tx: &SyncSender<Frame>, event: Event, seq: &mut u64) -> bool {
    let next = seq.saturating_add(1);
    let mut frame = Frame::Event {
        sequence: next,
        event,
    };
    let start = Instant::now();
    loop {
        match tx.try_send(frame) {
            Ok(()) => {
                *seq = next;
                return true;
            }
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(Frame::Event {
                event: Event::Stats(_) | Event::Log { .. },
                ..
            })) => return true,
            Err(TrySendError::Full(pending)) => {
                if start.elapsed() >= Duration::from_millis(50) {
                    return false;
                }
                frame = pending;
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

fn send_frame(tx: &SyncSender<Frame>, mut frame: Frame) -> Result<()> {
    let start = Instant::now();
    loop {
        match tx.try_send(frame) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Disconnected(_)) => return Err(Error::Io),
            Err(TrySendError::Full(pending)) => {
                if start.elapsed() >= Duration::from_secs(2) {
                    return Err(Error::Timeout);
                }
                frame = pending;
                thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

/// Assigns `sequence` only when an event is actually enqueued for delivery,
/// so dropping lossy `Stats`/`Log` events under backpressure never creates
/// false sequence gaps on the client.
fn send_event(tx: &SyncSender<Frame>, event: Event, seq: &mut u64) -> Result<()> {
    let next = seq.saturating_add(1);
    let mut frame = Frame::Event {
        sequence: next,
        event,
    };
    let start = Instant::now();
    loop {
        match tx.try_send(frame) {
            Ok(()) => {
                *seq = next;
                return Ok(());
            }
            Err(TrySendError::Disconnected(_)) => return Err(Error::Io),
            Err(TrySendError::Full(Frame::Event {
                event: Event::Stats(_) | Event::Log { .. },
                ..
            })) => return Ok(()),
            Err(TrySendError::Full(pending)) => {
                if start.elapsed() >= Duration::from_secs(2) {
                    return Err(Error::Timeout);
                }
                frame = pending;
                thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_stats_and_log_never_create_sequence_gaps() {
        let (tx, rx) = mpsc::sync_channel::<Frame>(2);
        let mut seq = 0u64;
        send_event(&tx, Event::Catalog, &mut seq).unwrap();
        send_event(&tx, Event::Catalog, &mut seq).unwrap();
        assert_eq!(seq, 2);
        // Channel is now full: lossy Stats and Log must be dropped without advancing `seq`.
        send_event(&tx, Event::Stats(Stats::default()), &mut seq).unwrap();
        send_event(
            &tx,
            Event::Log {
                at: 1,
                level: Level::Info,
                message: Log::Started,
                code: None,
            },
            &mut seq,
        )
        .unwrap();
        assert_eq!(seq, 2);
        // Drain one slot and send a reliable event: sequence continues contiguously at 3.
        let first = rx.recv().unwrap();
        assert!(matches!(first, Frame::Event { sequence: 1, .. }));
        send_event(&tx, Event::Catalog, &mut seq).unwrap();
        assert_eq!(seq, 3);
        let second = rx.recv().unwrap();
        let third = rx.recv().unwrap();
        assert!(matches!(second, Frame::Event { sequence: 2, .. }));
        assert!(matches!(third, Frame::Event { sequence: 3, .. }));
    }
}
