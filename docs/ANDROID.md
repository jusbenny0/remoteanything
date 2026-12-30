# Android app

A thin shell around the [web client](WEB.md): the computer serves the same page
to it as to a browser. What the app adds is the check that a page cannot do, that
it is talking to **this** computer, and the code scanner. Android 10 or newer.

## Connecting

1. Run `ractl pair` on the computer and scan the code in the app. The link from
   the code can also be shared to the app as text; it asks before it connects.
2. Or run `ractl pair --pin` and enter the address. The app shows the
   fingerprint of the certificate it sees, and `ractl` prints the right one.
   Continue only if they are the same.

To change or forget the computer, hold the icon of the app and choose **Change
computer**. The same button is there while the computer does not answer.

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

Hold the icon and choose **Outside the app**, or open **Change computer**.

- **Widget:** play or pause, next, volume, and a button that asks whether to lock
  the computer or put it to sleep. It connects when it is pressed, so it shows no
  state. When something goes wrong, it says so in its first line.
- **Media in the notifications:** what plays, with buttons for the player and the
  volume, also while the phone is locked. Off at first. It is connected only while
  the screen is on. After the phone restarts it comes back when the app is opened,
  because Android does not let it start by itself.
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
- A name, such as that from Tailscale, is looked up once and the page is opened
  by its number. The agent then shows its own certificate, not the one made for
  browsers. If the number changes, pair again.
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
Unit tests cover reading codes and addresses, the fingerprint against a real TLS
server, signing in, and where a packet to wake the computer goes.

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
- Finding computers in the network, and going over from the local address to
  Tailscale.
