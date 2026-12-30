# Away from home

At home the phone reaches the computer over your Wi-Fi. Anywhere else it needs
[Tailscale](https://tailscale.com), a free app that joins your own devices into
one private network over the internet. You install it on the computer and on the
phone and sign in on both. You do not have to change anything in your router.

Do this **at home, with both devices at hand**. The
phone has to be connected to the computer once before you leave.

Tailscale is a separate service by another company. It is
[free for personal use](https://tailscale.com/pricing). You sign in with an account
you already have, such as Google, Microsoft, Apple or GitHub.

## 1. The computer

RemoteAnything should already be [installed](../README.md#install).

Open the program *Terminal* (in Plasma *Konsole*) from the menu of applications, paste
each command with Ctrl+Shift+V and press Enter; when it asks for your password, nothing shows
while you type.

1. Install Tailscale:

   ```sh
   curl -fsSL https://tailscale.com/install.sh | sh
   ```

   If `curl` is missing, install it first, on Debian and Ubuntu with
   `sudo apt install curl`, and run the line again. If it does not know your system, choose it on
   [Tailscale's download page](https://tailscale.com/download).

2. Turn it on now and at every start, then connect:

   ```sh
   sudo systemctl enable --now tailscaled
   sudo tailscale up
   ```

   The second command prints a link. Open it and sign in. Remember which account
   you used.

3. Let RemoteAnything through the firewall for Tailscale:

   ```sh
   remoteanything-setup
   ```

   It asks for your password if you have a firewall. Do this also if you installed
   RemoteAnything before you had Tailscale. If the terminal says *command not
   found*, write `~/.local/bin/` before it: `~/.local/bin/remoteanything-setup`.
   The same goes for `ractl` below.

4. Check:

   ```sh
   ractl doctor
   ```

   One line should say `Tailscale is connected`.

## 2. The phone

1. Install the app **Tailscale** from
   [Google Play](https://play.google.com/store/apps/details?id=com.tailscale.ipn)
   (Android 8 or newer) or the App Store (iOS 16 or newer).
2. Open it, choose **Get Started** and allow the VPN connection it asks for.
3. Sign in with **the same account** as on the computer.

Only the traffic between your devices goes through Tailscale. Other apps and
pages use the internet as before.

## 3. Connect them

### With the Android app

Open [the app](ANDROID.md) once **at home** while Tailscale is on at the computer.
It learns the new address by itself, and you do not have to pair again. Hold the
icon of the app and choose **Connection** to see it. Then
[try it](#try-it).

If it does not appear there, update RemoteAnything on the computer and scan its code
in the app once more.

### In a browser

A browser treats every address as another site. So a phone that you connected
over Wi-Fi has to be connected once more, now with the Tailscale address.

1. On the computer run this in a terminal. The window cannot choose the address.

   ```sh
   ractl pair
   ```

   If the terminal says *command not found*, run `~/.local/bin/ractl pair`.

   Above the code is a line *Other addresses, chosen with --address*. Find the one
   that ends in `.ts.net:9797`, for example `desk.example.ts.net:9797`. If there is
   no such line, look at the address in the link above the code: it may be the one
   from Tailscale already.

2. Stop it with Ctrl and C, and run it again with that address:

   ```sh
   ractl pair --address desk.example.ts.net
   ```

3. Scan the code. The browser warns once, because the computer made its
   certificate itself. [How to check it](TROUBLESHOOTING.md#the-browser-warns-about-the-certificate).
4. If the phone shows the same number as the computer, answer `y` to *Allow?*. The
   next question, about files, clipboard, screen and lights, is up to you; Enter means no.

Save the page as a bookmark or on the home screen. The same address also works at
home while Tailscale is on, so this one is enough. You can remove the first one:
`ractl devices` lists the phones, `ractl revoke ID` removes one.

### Try it

Turn off Wi-Fi on the phone, so that it uses mobile data, and move
the pointer. If that works, it works away from home too.

## Before you leave

- **The computer has to be on, awake and logged in.** Nothing can wake it from
  outside, unless another computer at home with RemoteAnything is on, to which the
  phone is connected too. That one can [wake it](SETUP.md#waking-other-computers).
- **Turn off the expiry of its key.** By default a device has to sign in to
  Tailscale again after 180 days, and until you do that it is cut off. On the
  [Machines page](https://console.tailscale.com/admin/machines) open the menu at the
  end of the line of the computer and choose **Disable Key Expiry**.

## When it does not connect

Go from the top. Most problems end at one of the first three.

| Check | What to do |
|---|---|
| Is Tailscale connected on the phone? | Open the app and turn it on. Android and iPhones allow only one VPN at a time, so another VPN app switches it off. |
| Is it connected on the computer? | `tailscale status` lists your devices, and the phone should be among them. If it says that it is stopped or logged out: `sudo tailscale up`. |
| Do both use the same account? | Both have to be on the [Machines page](https://console.tailscale.com/admin/machines). If one is missing, sign out there and sign in with the right account. |
| Does a device say *Needs approval* there, or that its key has expired? | Approve it in the menu at the end of its line. If the key has expired, sign in again on that device; on the computer with `sudo tailscale up --force-reauth`. |
| In a browser: did you open the address from Tailscale? | It ends in `.ts.net:9797` or begins with `100.`. An address such as `192.168.1.20` works only at home. |
| Does the name not open? | Use the number: `tailscale ip -4` prints it, then `ractl pair --address 100.…`. Names need [MagicDNS](https://tailscale.com/kb/1081/magicdns), which older accounts may have turned off. |
| Is the firewall closed for Tailscale? | `ractl doctor` says so. Run `remoteanything-setup`, or `remoteanything-setup --tailscale` if you once refused it with `--no-tailscale`. |
| Did you set `interfaces` in `config.toml`? | Add `"tailscale0"` to the list and run `systemctl --user restart remoteanything`. |

From the computer, `tailscale ping PHONE` with the name from `tailscale status`
tells whether the two reach each other at all. If they do, and the page still does
not open, the cause is on the side of RemoteAnything: the firewall, the address, or
the agent is not running. `ractl doctor` finds these.

It works but it is slow? Tailscale sends the data over another computer when
the two cannot reach each other directly. `tailscale status` then says `relay`
or `peer-relay` instead of `direct`. That depends on the networks in between.
[More about it](https://tailscale.com/docs/reference/connection-types).

## Without the browser warning

This is optional, and the Android app does not need it. Tailscale can get a certificate that browsers trust. The page
then opens without a warning, and a wrong computer cannot pretend to be yours.

**It makes the full name of your computer public,** in a list of all certificates
on the web, and it stays there. If the name of the computer says something you want
to keep to yourself, rename it first or leave this out.

This was tested only with a stand-in for Tailscale, not with a real certificate.

1. On the [DNS page](https://console.tailscale.com/admin/dns) of Tailscale, turn on
   **MagicDNS** if it is off. Under **HTTPS Certificates** choose
   **Enable HTTPS**.
2. On the computer, once:

   ```sh
   sudo tailscale set --operator=$USER
   echo 'tailscale_https = true' >> ~/.config/remoteanything/config.toml
   systemctl --user restart remoteanything
   ```

   The first line lets you, and so RemoteAnything, change settings of Tailscale
   without a password. If you already have a line `tailscale_https` in that file,
   change it instead of adding another.

3. Wait two minutes, then run `ractl pair`. If the link above the code does not end in
   `.ts.net:9797`, run `ractl doctor`. It says why there is no certificate.
4. Scan the code. The browser must not warn any more. If it does, stop.
