# Android app

A thin shell around the [web client](WEB.md): the computer serves the same page
to it as to a browser. What the app adds is the check that a page cannot do, that
it is talking to **this** computer, and the code scanner. Android 10 or newer.

## Installing

The app comes with version 0.3.0 as an `.apk` file on
[the release page](https://github.com/jusbenny0/remoteanything/releases/latest), not
in the Play Store. Open the page on the phone, download the file and open it.
Android asks whether the browser may install apps; allow it for this file. The
computer needs RemoteAnything [installed](../README.md#install) too.

## Connecting

1. Open RemoteAnything on the computer, choose *Connect a phone*, or run
   `ractl pair`, and scan the code in the app. The link from
   the code can also be shared to the app as text; it asks before it connects.
2. Or run `ractl pair --pin` and enter the address. The app shows the
   fingerprint of the certificate it sees, and `ractl` prints the right one.
   Continue only if they are the same.

Hold the icon of the app and choose **Connection** to see the addresses of the
computer and which one is in use, to add or remove one, to pair another computer
or to forget this one. The same button is there while the computer does not answer.

## At home and away

One pairing serves all addresses of the computer. After every login the agent
tells its present ones, in the local network and in Tailscale. The app tries all
of them at once, gives the local ones a head start of 0.3 s, and takes the first
where the computer proves that it has the key of the right certificate. It looks
again when a network comes or goes and after a connection that ended early. An
address where the page did not get through is the last choice for a minute.

If none answers, for example because a new router gave the computer another
address, the app looks for it with DNS-SD. It goes by the announced fingerprint,
never by the name, and even that is only a hint: the address is kept after the
computer answered there. The last two are kept, beside those that it told itself.

While the app is not seen it neither tries again nor looks around, to spare the
battery. It starts at once when it is seen again.

This needs an agent that knows the `Host` name `<server id>.remoteanything.internal`.
With an older one the app keeps to the address it was paired at. After updating
the agent, scan its code once more; the app offers it when the computer does not
answer. The phone then counts as a new device, and `ractl revoke` takes the old
one away.

### Setting up Tailscale

[Away from home](TAILSCALE.md) has the steps for the computer and the phone. With
the app you do not pair again: open it once at home while Tailscale runs on the
computer, and it learns the new address. Certificates and HTTPS from Tailscale are
not needed, because the app checks the certificate of the agent itself.

## Volume buttons

While the page is in front and connected, the buttons on the side of the phone
change the volume of the computer. The page asks for them, so with an older agent,
without the permission or with the setting off they change the phone as usual.

## Waking the computer

While the computer does not answer, **Wake up** sends it a Wake on LAN packet. The
app asks for the hardware addresses (`wake.list`) once a day while the computer
runs, so it has to have been connected once since the update, and this phone needs
the permission `wake`. The computer has to allow waking in its firmware and for its
network card. By cable that usually works, over Wi-Fi rarely.

The packet goes only into a Wi-Fi or a cable network that contains one of the
addresses where the computer was reachable. Elsewhere the app says so and sends
nothing. It cannot tell apart two networks that use the same numbers: Android
shows the name of a Wi-Fi only to apps that may know the location.

## Outside the app

Hold the icon and choose **Outside the app**, or open **Connection**.

- **Widgets:** three of them. They connect when they are touched and keep no
  connection, so they show what the computer told last.
  - **Media:** play or pause, next and volume. Higher it also has what plays, until
    that is over.
  - **Light:** one light of the computer. A touch turns it on or off, and there are
    steps of brightness and a few shades. With several lights it asks for which one
    it is. The phone needs the permission `lights`.
  - **Computer:** whether it answered last and when, lock and sleep, which ask
    first, and waking it when it does not answer.

  When something goes wrong, the widget says so, and in one row a further button
  does. What a person has to do something about, such as pairing again, stays until
  it works.
- **Media in the notifications:** what plays, with buttons for the player and the
  volume, also while the phone is locked. Off at first. It is connected only while
  the screen is on. After the phone restarts it comes back when the app is opened,
  because Android does not let it start by itself. Buttons of headphones are for the
  computer only while it plays, or after the phone paused it, and never while the
  phone plays something itself or the screen is off.
- **Quick Settings tile:** play or pause, also while the phone is locked. Off at
  first.

Whoever holds the locked phone can use the last two once they are on. They reach
the players and the volume, nothing else: locking and sleep need the unlocked phone
and a second touch, and restarting or turning off is not offered at all.

## What is checked

- `res/xml/network.xml` trusts no authority and allows nothing unencrypted. So
  the WebView reports every certificate, that of a WebSocket too, and the app
  accepts only the one with the stored SHA-256 fingerprint. It is the one from
  the QR code or the one a person compared. Any other is refused, also one that
  is publicly valid, and the page is closed.
- The page is opened by one name at every address, so its origin and the key of
  the phone stay. The app is the proxy of the WebView: it takes only connections
  to that name, on the loopback interface, and passes the bytes to the address
  that works. The encryption goes from the WebView to the agent, so the app reads
  nothing on the way, and the check above holds for every connection.
- The page can open its own origin only. Other addresses are refused.
- Files are saved through a connection of the app that checks the same
  fingerprint. The address of a file works once, so the app fetches it in place
  of the page.
- The key of the phone stays in the storage of the page, as in a browser. It is
  left out of backups and deleted when the computer is forgotten or replaced.
- What the app does without the page uses the same key, and so the same device and
  the same permissions. The WebView does not let the key be read, so the app does
  not copy it: a page of the app with the origin of the client, loaded without the
  network, lets the WebView sign the login (`Signer.kt`). The connection accepts
  only the stored fingerprint and signs for that one.
- A WebView without Ed25519, before version 137, cannot guard the key. Then the
  page still works, but nothing outside of it does until the WebView is updated
  and the phone paired again.

Permissions: network, vibration, the camera when a code is scanned, and a service
in the foreground for the notification.

## Parts

Kotlin with AndroidX. The scanner is CameraX with `com.google.zxing:core`, which
only decodes and needs no Google services. Connections of the app use OkHttp.
Unit tests cover reading codes and addresses, the fingerprint and the way between
several addresses against real TLS servers, signing in, and where a packet to wake
the computer goes.

## Building

Needs JDK 17 and the Android SDK 37.

```sh
cd apps/android
./gradlew testDebugUnitTest assembleRelease
```

A release is signed if `REMOTEANYTHING_SIGNING` names a properties file with
`file`, `password` and `alias` of a key store. Keep it outside of the repository:
updates install only over an app signed with the same key.

## Not there yet

- More computers. The client opens each from its own origin, so the app needs a
  fingerprint for each and a way to delete the storage of one.
- Volume buttons while the screen is off. The session of the notification could
  have a remote volume, but the buttons would then never change the phone while the
  computer plays, and the connection would have to last while the screen is off.
