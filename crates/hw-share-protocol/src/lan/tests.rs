//! Full wire tests on isolated ephemeral loopback sockets. No discovery broadcasts.
use super::*;
use std::fs;

fn endpoint(dir: &Path, mobile: bool) -> Result<(Arc<Endpoint>, mpsc::Receiver<TransferEvent>)> {
    let (tx, rx) = mpsc::channel();
    let name = if mobile { "移动端" } else { "桌面端" };
    let prefs = Preferences {
        name: name.to_owned(),
        save_dir: dir.join("Inbox").to_str().unwrap().to_owned(),
    };
    let id = Identity::load(&dir.join(format!("{name}.pem")))?;
    Ok((
        Arc::new(Endpoint::new(
            prefs,
            id,
            mobile,
            Arc::new(move |event| {
                let _ = tx.send(event);
            }),
        )),
        rx,
    ))
}

fn files(dir: &Path, n: usize) -> Vec<FileGrant> {
    (0..n)
        .map(|i| {
            let name = format!("文档-{i}.bin");
            let path = dir.join(&name);
            let size = if i == 0 { 262181 } else { i * 23 };
            fs::write(&path, vec![i as u8; size]).unwrap();
            hw_share_platform::files::grant_file(&path, i as u64).unwrap()
        })
        .collect()
}

fn peer(port: u16) -> Peer {
    Peer {
        name: "测试".into(),
        host: "127.0.0.1".into(),
        port,
        kind: PeerKind::Computer,
        id: "chosen".into(),
    }
}

fn offer(rx: &mpsc::Receiver<TransferEvent>) -> Result<Offer> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(12) {
        if let TransferEvent::Offer(o) = rx
            .recv_timeout(Duration::from_secs(12))
            .context("waiting for the incoming offer")?
        {
            return Ok(o);
        }
    }
    anyhow::bail!("missing offer")
}

#[test]
fn desktop_to_mobile_requires_consent_and_preserves_contents() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (desktop, outgoing) = endpoint(dir.path(), false)?;
    let (mobile, events) = endpoint(dir.path(), true)?;
    let inbox = dir.path().join("Inbox");
    let mut last: Option<String> = None;
    for (n, consent) in [(1, false), (1, true), (37, true)] {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let target = peer(server.local_addr()?.port());
        let identity = discovery::selected_id(&mobile.identity.id);
        let items = files(dir.path(), n);
        let sender = desktop.clone();
        let receiver = mobile.clone();
        let receiving =
            thread::spawn(move || receiver.receive(&Job::default(), server.accept()?.0, "test"));
        let sending =
            thread::spawn(move || sender.send(&Job::default(), &target, &identity, &items));
        let o = offer(&events)?;
        assert_eq!(o.count, n as u64);
        // Waiting for consent is not sending. In particular there is no zero
        // byte speed update from opening the control channel.
        assert!(outgoing.try_recv().is_err());
        assert_eq!(o.name, "桌面端");
        if let Some(old) = last.take() {
            assert!(mobile.answer(&old, true).is_err());
        }
        if n == 1 {
            assert!(!inbox.exists());
        }
        mobile.answer(&o.offer_id, consent).unwrap();
        last = Some(o.offer_id);
        let sent = sending.join().unwrap();
        let received = receiving.join().unwrap();
        received?;
        let updates: Vec<_> = outgoing.try_iter().collect();
        if !consent {
            assert!(updates.is_empty());
            assert!(sent.is_err());
            assert!(!inbox.exists());
        } else {
            assert_eq!(sent?.bytes, o.bytes);
            assert!(matches!(
                updates.first(),
                Some(TransferEvent::Progress(p)) if p.direction == Direction::Send && p.bytes == 0
            ));
            assert!(matches!(
                updates.last(),
                Some(TransferEvent::Progress(p)) if p.bytes == o.bytes
            ));
            for i in 0..n {
                let name = format!("文档-{i}.bin");
                assert_eq!(
                    fs::read(dir.path().join(&name))?,
                    fs::read(inbox.join(&name))?
                );
            }
        }
    }
    Ok(())
}

#[test]
fn timeout_disconnect_and_cancel_revoke_pending_grants() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (host, rx) = endpoint(dir.path(), false)?;
    for disconnect in [true, false] {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let job = Job::default();
        let _tcp = job.connect(server.local_addr()?)?;
        let stream = server.accept()?.0;
        let rx_host = host.clone();
        let check = thread::spawn(move || {
            rx_host.confirm(
                &stream,
                &auth::Invitation {
                    name: "X".into(),
                    bytes: 1,
                    count: 1,
                },
                Duration::from_millis(210),
            )
        });
        let o = offer(&rx)?;
        if disconnect {
            job.cancel();
        }
        assert!(!check.join().unwrap()?);
        assert!(host.answer(&o.offer_id, true).is_err());
    }
    assert!(!dir.path().join("Inbox").exists());
    Ok(())
}

#[test]
fn changed_recipient_rejected_before_any_offer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (sender, _) = endpoint(dir.path(), true)?;
    let (receiver, events) = endpoint(dir.path(), false)?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let target = peer(server.local_addr()?.port());
    let handle =
        thread::spawn(move || receiver.receive(&Job::default(), server.accept()?.0, "test"));
    let result = sender.send(
        &Job::default(),
        &target,
        "another-recipient",
        &files(dir.path(), 1),
    );
    assert!(result.unwrap_err().to_string().contains("身份已变化"));
    assert!(handle.join().unwrap().is_err());
    assert!(events.try_recv().is_err());
    assert!(!dir.path().join("Inbox").exists());
    Ok(())
}

#[test]
fn job_does_not_hold_closed_channels_and_cancels_all_live_ones() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let job = Job::default();
    let connect = || -> Result<_> {
        let client = job.connect(listener.local_addr()?)?;
        let peer = listener.accept()?.0;
        peer.set_read_timeout(Some(Duration::from_secs(3)))?;
        Ok((client, peer))
    };

    let (control, first) = connect()?;
    let (preview, second) = connect()?;
    let (data, third) = connect()?;

    // A finished channel must close even while the job and other channels live.
    drop(preview);
    assert_eq!(second.peek(&mut [0]).context("preview stayed open")?, 0);
    job.check()?;
    job.cancel();
    assert_eq!(first.peek(&mut [0]).context("control stayed open")?, 0);
    assert_eq!(third.peek(&mut [0]).context("data stayed open")?, 0);
    assert!(job.connect(listener.local_addr()?).is_err());
    drop((control, data));
    Ok(())
}

#[test]
fn cancellation_before_registration_and_late_cancellation_are_scoped_to_one_send() {
    let mut outgoing = Outgoing::default();
    outgoing.cancel(1);
    assert!(outgoing.begin(1).is_err());
    assert!(outgoing.active.is_none());

    let second = outgoing.begin(2).unwrap();
    outgoing.cancel(1);
    assert!(second.check().is_ok());
    assert!(outgoing.begin(3).is_err());
    outgoing.cancel(2);
    assert!(second.check().is_err());
    outgoing.active = None;
    assert!(outgoing.begin(3).unwrap().check().is_ok());
}

#[test]
fn cancelling_the_sender_closes_the_prompt_without_writing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (sender, _) = endpoint(dir.path(), true)?;
    let (receiver, events) = endpoint(dir.path(), false)?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let target = peer(server.local_addr()?.port());
    let expected = receiver.identity.id.clone();
    let items = files(dir.path(), 1);
    let endpoint = receiver.clone();
    let handle =
        thread::spawn(move || endpoint.receive(&Job::default(), server.accept()?.0, "test"));
    let job = Arc::new(Job::default());
    let tx = job.clone();
    let sending = thread::spawn(move || sender.send(&tx, &target, &expected, &items));
    let o = offer(&events)?;
    job.cancel();
    let event = events
        .recv_timeout(Duration::from_secs(3))
        .context("waiting for OfferClosed after sender cancellation")?;
    assert!(matches!(event, TransferEvent::OfferClosed{offer_id} if offer_id==o.offer_id));
    assert!(receiver.answer(&o.offer_id, true).is_err());
    assert!(sending.join().unwrap().is_err());
    handle.join().unwrap()?;
    assert!(!dir.path().join("Inbox").exists());
    Ok(())
}

#[test]
fn account_probe_does_not_block_a_phone_offer() -> Result<()> {
    use std::io::Write;
    let dir = tempfile::tempdir()?;
    let (phone, _) = endpoint(dir.path(), true)?;
    let (desktop, events) = endpoint(dir.path(), false)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    let mut probe = TcpStream::connect(addr)?;
    probe.set_read_timeout(Some(Duration::from_secs(3)))?;
    probe.write_all(&wire::frame(1, 1, 0, br#"{"AUTH_START_STATE":1}"#)?)?;
    desktop.start_incoming(listener.accept()?.0, "probe".into());

    let items = files(dir.path(), 1);
    let send = || -> Result<_> {
        let sender = phone.clone();
        let expected = desktop.identity.id.clone();
        let items = items.clone();
        let sending = thread::spawn(move || {
            sender.send(&Job::default(), &peer(addr.port()), &expected, &items)
        });
        desktop.start_incoming(listener.accept()?.0, "phone".into());
        Ok(sending)
    };
    let first = send()?;
    let prompt = offer(&events)?;
    // A second genuine offer must not displace or share the first decision.
    assert!(send()?.join().unwrap().is_err());
    assert!(events.try_recv().is_err());
    assert!(!dir.path().join("Inbox").exists());
    desktop.answer(&prompt.offer_id, true).unwrap();
    assert_eq!(first.join().unwrap()?.bytes, prompt.bytes);
    assert_eq!(
        fs::read(dir.path().join("Inbox").join(&items[0].name))?,
        fs::read(&items[0].resource)?
    );
    desktop.shutdown();
    assert_eq!(probe.peek(&mut [0])?, 0);
    Ok(())
}

#[test]
fn idle_connections_are_bounded_and_cancelled_on_shutdown() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (host, events) = endpoint(dir.path(), false)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let connect = || -> Result<TcpStream> {
        let client = TcpStream::connect(listener.local_addr()?)?;
        client.set_read_timeout(Some(Duration::from_secs(3)))?;
        host.start_incoming(listener.accept()?.0, "probe".into());
        Ok(client)
    };
    let clients = (0..MAX_INCOMING)
        .map(|_| connect())
        .collect::<Result<Vec<_>>>()?;
    assert_eq!(connect()?.peek(&mut [0])?, 0);
    host.shutdown();
    for client in clients {
        assert_eq!(client.peek(&mut [0])?, 0);
    }
    assert!(events.try_recv().is_err());
    Ok(())
}

#[test]
fn remote_labels_and_advertised_device_types_are_consistent() {
    assert_eq!(label(" \u{200b}a\u{2060}b\u{202e}\u{feff}\n"), "ab");
    assert_eq!(device_type(Platform::OpenHarmony.is_mobile()), 14);
    assert_eq!(device_type(Platform::Windows.is_mobile()), 12);
}
