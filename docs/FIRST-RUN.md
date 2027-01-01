# First run, screen by screen

This is a walkthrough of the screens in the source, with the places where a new
user can get stuck. The Windows preview is unreleased and has not been tried
on a real Windows PC. The download and system screens depend on the browser,
desktop and Windows version.

## Windows

| Screen | What can get in the way |
|---|---|
| 1. Download page and Downloads | The preview is not on the public release page. The name to look for when testing is `RemoteAnything-Setup.exe`. |
| 2. Browser download warning, if shown | The browser can warn that the file is uncommon; a user needs to know where the file came from. |
| 3. Blue Windows warning, if shown | The file is unsigned. **More info** reveals **Run anyway**, which is only for the installer from the project’s page. If Windows blocks it outright, stop. |
| 4. Installer language, if asked | The user needs to choose the language they read. |
| 5. Installer permission page | The page asks the user to click **Next** and explains the upcoming Windows question in terms of letting a phone connect at home. |
| 6. Windows permission prompt | The prompt names **Network Command Shell**, not RemoteAnything. The installer asks for one inbound rule for the agent, on the Private profile only. Without permission, setup finishes and the phone may be unable to connect. |
| 7. Progress and finish | Keep the launch choice selected and click **Finish**. If it was cleared, open RemoteAnything from Start. |
| 8. RemoteAnything window | A stopped agent offers **Start**. If Windows treats the connection as public and the agent only listens locally, connecting the phone goes nowhere until the connection is fixed. |
| 9. **Are you at home?**, if needed | **Settings** asks the user to check that this is a home network. On **Network & internet**, use **Properties** for the current home connection and choose **Private network**, then return and click **Connect a phone**. This changes how Windows treats that network and can affect sharing. The app opens settings without requesting elevation or choosing a connection on the user's behalf. |

Windows offers [settings links for Wi-Fi and Ethernet separately](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings).
**Network & internet** shows the current connection and gives the user a chance
to check its name before changing anything. Multiple adapters, a change of network
while answering and Windows policies can make an automatic change unsafe.

## Linux

| Screen | What can get in the way |
|---|---|
| 1. Release page and Downloads | Fedora uses the RPM, Debian and Ubuntu use the DEB; the extensions alone give a beginner no clue. |
| 2. Package installer | The **Install** button, unsigned-file warning and request for a password differ by desktop. Use the package from the project page and ask a grown-up about permissions. |
| 3. App menu | The package does not start the agent. Find and open **RemoteAnything**. The command-line installer opens the window on its own when a desktop is available. |
| 4. **Choose your home network** | A beginner may not know the name of the Wi-Fi, or that a cable connection should be chosen only if it stays at home. Wi-Fi without a password is unavailable. The technical changes are under **Details**. |
| 5. System password prompt, if needed | A regular login password can be confused with permission to change the computer. Ask someone who administers it. If access to the mouse still hasn't taken effect, the window may ask for a reboot. |

## On both

| Screen | What can get in the way |
|---|---|
| 1. Square code on the computer | The camera must see the code and the phone must be able to reach the computer. **Show a new code** restarts an expired invitation. An open window with no code offers **Connect a phone**. |
| 2. Phone Camera and link | Pointing the camera alone does nothing until the link is tapped. Guest Wi-Fi and mobile data can leave the phone unable to reach the computer. |
| 3. Browser warning, if shown | It is easy to confuse this with the blue Windows warning or bypass it without checking. The window explains how to compare the fingerprint under **Details**, at home only. Some browsers don't expose what is needed to check it. Stop if it can't be checked. |
| 4. Connecting and number on the phone | The phone waits for a decision on the computer. A stale code needs a new scan. |
| 5. Number and approval on the computer | Compare both numbers before clicking **Allow**. The extra permissions are optional and off by default. Extra buttons for apps may be offered separately. |
| 6. Connected on the computer, controls on the phone | **Done** closes the confirmation on the computer. Some browsers first ask whether to remember the connection, since access can outlive the open tab. |
| 7. Mouse and first-use tips | The phone opens the remotes list. Tap **Mouse**, close the tips, and slide a finger on the empty pad. Looking at that pad alone gives little clue about where to move a finger. |

The window and phone labels come from `crates/window/page/page.js` and
`apps/web/src/screens/pair.tsx`. The Windows installer comes from
`packaging/windows/setup.iss`. The Rust window decides which page appears.
