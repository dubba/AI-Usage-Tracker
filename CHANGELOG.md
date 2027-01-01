# Changelog

## Unreleased (1 change)

### Fixed (1)

- The scroll bar in the window that shows what changed in an update now uses your accent color, like the other scroll bars, instead of gray.

## v0.7.11 - 2026-12-31 (10 changes)

### Fixed (4)

- On Windows, Sync Devices now opens Quick Share (Google's or Samsung's) with the file already in it on more PCs. Where it can't, it opens Quick Share and gives you the file to drag in, or to find with **Show file in Explorer**. Without Quick Share, it links to the download and offers **Save to a File** and **Open Windows Share**.
- Sync Devices no longer gets stuck when accounts arrive by Quick Share or AirDrop: the file was opened, but Add Accounts did not always appear.
- On Android, while Sync Devices shows its link code, the app is now offered when you open the received file from Quick Share, also on phones that didn't list it. The rest of the time it still isn't offered for other files.
- On Mac and iPhone, Sync Devices now uses Wi-Fi as soon as you allow local network access, instead of only the next time you show a link code.

### Improved (6)

- On Windows, when you receive in Sync Devices, the popup about letting other devices find this PC now opens Quick Share, where that is set. Without Quick Share, it links to the download and opens Windows' Nearby sharing instead.
- Sync Devices connects faster over Wi-Fi, usually in about a second or less instead of several, and picks up a file sent by AirDrop or Quick Share sooner.
- On Mac and iPhone, when local network access is off, Sync Devices now says so in a popup with a button that opens Settings, instead of quietly going by AirDrop.
- The app has less to load before its first screen: Settings, Usage and the windows for adding, syncing and changing accounts are loaded right after it.
- Refreshing uses less data and fewer connections, and on Mac and Windows it now follows the computer's proxy settings.
- The Android download is about a quarter smaller (14 MB instead of 19), and the Windows installer too.

## v0.7.10 - 2026-12-24 (18 changes)

### Security (2)

- On Android, a sign-in popup can now open only the sign-in pages of the providers and the services they use, as on iPhone, Mac and Windows.
- The copies of sign-ins and encryption keys that Sync Devices makes in memory for a transfer are now wiped as soon as it is done with them, also when the transfer fails.

### Improved (9)

- Account cards now update within a moment of new usage arriving, instead of up to 30 seconds later, and during a long refresh they fill in as each account finishes.
- The app does much less while it is open and nothing is happening: it no longer asks itself for the latest accounts every 30 seconds.
- Signing in and Sync Devices show each step as soon as it happens, and no longer check for it about once a second.
- On phones, the gear next to the Settings title no longer sits inside a box, and it is now the same size as the title text.
- The app starts with less to do: cleaning up after earlier runs now happens just after it opens, and usage history is read only when it is needed. On Windows it no longer starts helper programs to protect its files.
- When a phone's notifications are turned off for the app, the alert settings of an account now say so, with a button that opens the phone's settings.
- On phones, refreshing in the background now follows the refresh interval in Settings (at most every 15 minutes) and stops when there is no account to refresh, which saves battery.
- Add Account now says what a sign-in is used for, and Sync Devices says that sign-ins are sent along with the accounts.
- Opening an older week in Usage no longer holds up a refresh that is saving new readings.

### Fixed (7)

- Closing Sync Devices right after opening it no longer leaves part of it running in the background.
- Leaving a Sync Devices code screen and starting again at once can no longer cancel the new code.
- A background refresh on a phone that runs out of time now stops cleanly and saves what it already has, instead of being cut off in the middle.
- The temporary browser data of a sign-in window is now deleted as soon as the window closes on Mac and Windows, instead of the next time the app starts.
- On iPhone and iPad, finishing a sign-in or removing an account now also clears what Google's sign-in leaves under youtube.com.
- On iPhone and iPad, an error in a sign-in popup can no longer close the whole app.
- On Android, closing the app during Sync Devices now releases the Wi-Fi connection it was holding.

## v0.7.9 - 2026-12-20 (31 changes)

### Security (5)

- On Mac and Windows, the sign-in window now opens only its own sign-in's return address on this computer, so another program listening on a local port can no longer receive the sign-in code. The app's sign-in listener also refuses requests from web pages that disguise themselves as this computer.
- Update checks now refuse to be redirected to an unencrypted address.
- The app's window no longer has permission to change Launch at Startup, send notifications or save the window layout by itself; the app does those from its own code, as it already did.
- **Copy Diagnostics** now also removes keys and tokens that sit inside web addresses, more kinds of sign-in values in addresses, and Windows user names written in lowercase.
- What a provider sends back is now checked before it is saved, the way accounts from another device already were: very long names and labels are cut short and hidden control characters are removed.

### Improved (9)

- **Copy Diagnostics** now shows how long the app took to start and how long each refresh took, per provider, which helps when reporting a slow app. The Claude limit-resets line now appears only when it changes instead of after every refresh, so the log keeps more history.
- The app now checks for updates once when it starts instead of two or three times, and with beta updates on, or on phones, each check downloads GitHub's release list once instead of up to three times.
- The app uses much less processor time while it is open. Countdowns and "Updated … ago" labels now change only when their text does instead of being redrawn every second, a refresh that brings no new numbers no longer redraws the account cards, and the window does no work at all while it is minimized or hidden (background refreshes carry on).
- The app opens faster, most of all with many accounts: the Usage page is built, and its history read, only when you first open it, and Settings only when you first open it.
- Opening the app, coming back to it and the refresh timer now refresh only the accounts that are due, instead of every account whenever one was due. An account that keeps failing is no longer retried sooner than it should be, and an account whose refresh just failed waits a full refresh interval before the next automatic try. **Refresh All** still refreshes every account.
- Refreshing no longer holds up the dashboard while usage is saved, accounts that finish refreshing together are saved at once, and the usage history is written less often.
- Scheduled refreshes now read each account's sign-in from memory instead of from the Keychain or the phone's secure storage every time; a sign-in not used for a refresh interval plus five minutes is dropped from memory.
- Google AI Studio accounts with Cloud usage refresh faster, asking for four quota figures at a time instead of one after another, and Claude accounts make one request fewer per refresh.
- Renaming an account, reordering, changing a setting, saving a group or notification settings and copying diagnostics no longer briefly freeze the window while the change is saved.

### Fixed (17)

- Editing a group no longer loses your unsaved changes every 30 seconds when the dashboard refreshes.
- Settings > Updates no longer shows a green "Up to date" when the update check failed or has not run yet. It now says "Couldn't check for updates" or "Not checked yet", and a failed check no longer hides an update found earlier.
- If an account's notification settings can't be loaded, the dialog now says so and offers Try Again, instead of showing the defaults and letting them be saved over your real settings.
- **Clear Usage History** now clears the charts on the Usage page right away instead of leaving the old bars until the next refresh.
- An OpenCode Go account no longer fails every refresh when its usage page contains certain characters or an unexpected reset time.
- On the Usage page, an Antigravity account's model groups now say "week ended" once their weekly limit resets, instead of showing last week's percentage as this week's, like the other accounts already did.
- On a French (AZERTY) keyboard, ⌘Q no longer counts as the Add Account shortcut, and keyboard shortcuts no longer act behind an open card menu or dropdown list.
- Pressing Escape in a confirmation shown over another dialog, as in Sync Devices, now closes only the confirmation. Choosing Notifications or Remove from an account card's menu no longer moves keyboard focus out of the dialog it opens.
- Changing two settings quickly no longer shows one of them going back to its old value or stops showing that it is still saving, and pressing Launch at Startup twice quickly no longer sends the same change twice.
- If choosing a Google Cloud project for Google AI Studio usage fails, the project list comes back so you can choose again. Before, every later attempt said another sign-in was in progress until the app restarted.
- On an iPad or a touchscreen computer with a keyboard, the focus outline now shows once you press Tab or an arrow key, so you can see where you are. Phones still show none.
- With a mouse or trackpad on an iPad or a touchscreen computer, holding a button down no longer shows its tooltip and swallows the click as if it were a long press on the screen.
- An account that takes longer than usual to refresh now shows its usage once the answer arrives, instead of a timeout error, and a slow account no longer keeps other accounts from refreshing.
- If saving the account order, a group or notification settings fails, the app no longer shows the change as if it had been saved, and two quick changes can no longer be saved in the wrong order.
- A usage alert is now shown even when the app cannot save that it was sent.
- Removing an account no longer reports a failure when the account was removed but cleaning up its groups or notification settings failed; that cleanup is tried again later.
- A ChatGPT account's usage history no longer saves a new reading on every refresh when only its reset time moved by a few seconds.

## v0.7.8 - 2026-12-17 (6 changes)

### Security (4)

- On iPhone and iPad, the app's data (your account list, usage history, logs and the website data from sign-ins) is no longer copied into iCloud or computer backups. Restoring a backup now brings the app back empty, ready to sign in again; your sign-ins were never in backups, so restored accounts could not have worked anyway.
- On Mac, iPhone, iPad and Windows, sign-ins left behind by accounts you have removed, by older versions or by an interrupted save are now deleted when the app starts, so old refresh tokens no longer sit in the Keychain or Windows Credential Manager. Nothing is deleted if the account list could not be read cleanly.
- On Windows, saved sign-ins now stay on this PC. They were stored in a form that, on a work or school PC with a roaming profile, could be copied to other computers you sign in to; existing ones are moved over when the app starts.
- On Android, another app can no longer make this app open one of its own private files by sending it a file link.

### Removed (2)

- Removed the **Paseo Bridge**, the optional local API that let other programs on this computer read your usage (Settings > Integrations, shown with Legacy Features on). The app no longer opens a local server, and the access token earlier versions saved for it is deleted from the Keychain, Credential Manager or the app's folder when the app starts. Sync Devices still works with older versions from 0.7.1 on.
- Removed the **Legacy Features** switch in Settings > Devices and everything it turned on in Sync Devices: the 6-digit code for older app versions and the QR codes (Show QR Code and Scan QR Code). Sync Devices now always uses the 12-letter link code, over Wi-Fi or as a file by AirDrop or Quick Share; typing a number in the code box says that codes are letters only and that a device showing 6 digits needs updating. The app no longer asks for the camera on any device, and no longer blocks screenshots, which it did only while QR codes were shown. A device on a version before 0.7.1, which shows only 6 digits, must be updated before it can sync with this one.

## v0.7.7 - 2026-12-13 (2 changes)

### Security (2)

- On phones, when an in-app sign-in ends (connected, failed, cancelled or timed out), the provider's website session and the data its pages stored are now cleared from the app instead of staying until the next sign-in, where on iPhone they were also included in device backups. This covers every provider on iPhone and iPad, and Grok, OpenCode Go and Google AI Studio on Android. Removing an account or deleting all app data now clears that site data too, not only the cookies. Your saved accounts are not affected.
- A specially crafted reply from a provider can no longer crash the app by getting past the limit on how deeply its data may nest.

## v0.7.6 - 2026-12-06 (1 change)

### Improved (1)

- Onboarding hint banners now include leading icons (an open hand for reordering cards and a downward arrow for pull-to-refresh).

## v0.7.5 - 2026-12-04 (10 changes)

### Improved (3)

- In **Sync Devices**, **Also sync settings and layout** is now asked only on the receiving device, on the **Add accounts** screen beside **Add Accounts** (for Wi-Fi, a file from AirDrop or Quick Share, and QR codes), instead of on both devices before choosing Send or Receive. It is still on by default. The sending device always sends its settings and layout, and the receiving device takes them only if the switch is on.
- In **Settings > Updates**, every state of the update action button (**Update**, **Download Update**, **Downloading…**, **Verifying…**, and **Installing…**) now uses the same accent-outlined dark style as **Check Now** instead of a solid green fill.
- On desktop account cards, expanded limit resets now arrange into a 2-column grid aligned with the usage meters above instead of stacking in a single wide column.

### Fixed (2)

- In **Sync Devices**, sending a transfer file from Windows now invokes Google **Quick Share for Windows** directly when installed so Android devices are discovered, and shows a **Quick Share Not Available** prompt with a **Save to a File** option if it falls back to the Windows Share panel.
- Claude limit reset grants with multiple remaining uses now expand into one row per remaining reset (each with its own **Use** button) and are counted accurately in the "more resets" toggle and confirmation dialog.

### Security (5)

- Cancelling a sign-in, or closing its window, at the moment the account is being saved can no longer save the account while showing the sign-in as cancelled. A cancel before the save stops it; one during the save lets it finish, and the account shows as connected.
- In **Sync Devices**, a device set to **Receive** can no longer be made to send its accounts by the device that enters its link code, and a device set to **Send** can no longer be made to receive. If both devices choose the same role, the link ends and nothing is transferred.
- Signing in and refreshing a sign-in no longer follow a redirect, so a redirect from a provider can never send your sign-in tokens or API key to another site.
- When **Sync Devices** turns on launch at startup on a Windows computer, it now uses the same quoted command as the switch in Settings, so Windows cannot start a different program from part of the app's path.
- Removing an account, clearing cached usage, or deleting all app data no longer leaves the removed details in a backup file. Deleting all app data also removes the app log, any files set aside as unreadable, and the last **Sync Devices** transfer file, which is now kept for 10 minutes at most.

## v0.7.4 - 2026-12-01 (9 changes)

### Improved (2)

- In **Sync Devices**, the **Show Link Code** and **Enter Link Code** screens now show a **Sending** or **Receiving** badge, **Show Link Code** frames the code with a soft top accent glow, and **Enter Link Code** frames the input in an accent-outlined box with a centered **Type code here** label.
- Dashboard summary strip pills and text are slightly more compact.

### Fixed (6)

- Free or cancelled Grok accounts whose usage response omits a funding plan and uses the generic "Grok Bot Plan" label now update their displayed plan to Free instead of keeping a stale plan.
- In **Sync Devices**, generating a new link code or retrying while a previous session is shutting down no longer lets the old session overwrite the new session's status or drop its network binding.
- In **Sync Devices**, clicking **Try Again** after the other device declines or cancels now clears the previous link code from the entry tiles.
- Segmented navigation and tab bar indicators now animate smoothly on the compositor.
- In **Sync Devices**, the **Sending** and **Receiving** role badges now render crisp, consistently sized arrow icons across Android, iOS, and desktop.
- In **Sync Devices**, Android-to-Windows **Quick Share** transfers now properly grant file read access through Android's share sheet and reliably detect incoming files on Windows even under brief file locks or nested Quick Share folders.

### Removed (1)

- Removed the **Open File from Files** fallback button from the Sync Devices link code screen on iPhone and iPad.

## v0.7.3 - 2026-11-26 (7 changes)

### Improved (5)

- In the **What's Changed** update dialog, **Close** now uses muted borderless styling on the left and **Update** uses the primary accent fill on the right.
- In **Sync Devices**, the help note under the link-code input now wraps with its network icon aligned to the first line, and **Create Group** account checkboxes center their checkmark.
- In **Settings > Devices**, the device pairing row is now titled **Sync Devices** with a **Sync** button.
- In **Create Group**, the account picker scrollbar now uses the 6px flush-right thumb style matching dropdown menus.
- In **Settings > General**, the **Accent Color** selector now shows a readable color name for custom colors instead of a hex code, and **Add AI Account** provider descriptions use concise "via …" wording.

### Fixed (2)

- Custom scrollbars in **Create Group** and dropdown menus now stay within list bounds during overscroll instead of extending the scrollable area at the bottom.
- Grok accounts now update their displayed plan name (including Free, SuperGrok, SuperGrok Plus, and SuperGrok Heavy) from usage responses so free or downgraded accounts no longer keep a stale plan.

## v0.7.2 - 2026-11-26 (8 changes)

### Improved (6)

- **Add AI Account** and **Create Group** now feature softened inputs, an elevated provider dropdown with provider icons, an elevated account list with **Select All** beside **Select Accounts** and **All Providers** on its own row, inline Group Name validation instead of a bottom alert, **Connect** as the main button label on **Add AI Account** (restored when an error is dismissed), and no auto-focus on **Group Name** on open so phone keyboards stay closed until tapped.
- The floating bottom navigation bar now casts a deeper shadow so it stands out above scrolled content, **Cancel** and **Back** buttons across modals use matching muted borderless styling, the phone drawer close (`×`) button uses a circular shape matching dialog close buttons, and **Sync Devices** refines its send, receive, and synced-settings descriptions.
- Compact desktop account cards now stay stacked in a single column at all window widths, with usage bars centered in the card and aligned consistently across rows regardless of bar count or reset-time length.
- Settings controls now use a calmer, more consistent layout: **Check Now**, **Sync Devices**, and **Delete** use outlined styling instead of solid fills (keeping a solid green fill only when an update is available), **View**, **Copy**, and **Clear** share a subtle neutral outline, and selector dropdowns (**Appearance**, **Accent Color**, and **Account Refresh**) use low-contrast pill buttons.
- On phones, the **App Settings** header now sits seamlessly on the page canvas with a framed gear badge and visible subtitle, scrolls with the cards instead of staying pinned at the top (preserving scroll position across tab switches), and Settings card headers use rounder top corners.
- In the **Black** appearance, cards now use a subtle near-black surface so they lift cleanly off the pure black page background.

### Fixed (2)

- On phones, opening or switching to Custom Color in Pick Accent Color no longer auto-focuses the hex input (so the on-screen keyboard stays closed until you tap it), and modals with an open keyboard now center across the full space up to the status bar instead of squeezing or hugging the keyboard.
- On mobile and touch screens, tooltips now appear only on long press instead of every tap (and no longer disappear as soon as your finger lifts), suppress unintended taps or touch menus during the hold, and stay hidden on red close (`×`) buttons.

## v0.7.1 - 2026-11-26 (12 changes)

### Added (2)

- Settings > General now includes an **Accent Color** option with a custom "Pick accent color" dialog (11 preset colors, tap a selected color again to toggle Light and Dark mode, and a **Custom Color** view with a color square, hue slider, hex input, and Reset). Your chosen color applies across the app, the desktop title bar and the Back button on sign-in pages, and stays saved across restarts and synced devices. On light colors such as Sky and Lavender, text on colored buttons, tooltips and tabs turns dark so it stays easy to read.
- On iPhone and iPad, Sync Devices now asks once for Downloads folder access so AirDrop transfer files saved to Files are picked up automatically when you return to the app, and also offers an "Open File from Files" fallback button on the link code screen.

### Improved (6)

- Dialogs have rounder corners and round close (X) buttons, and the Sync Devices "Sending by …" screen is calmer: one accent color for the current step and the main button, a quiet note instead of the "Why AirDrop?" card, and Done as the one filled button. Its first screen leads with "Send from this device" and "Receive on this device" as one card with arrows, with "Also sync settings and layout" as a switch below and the encryption note beside Cancel.
- When sending by AirDrop, Quick Share or Nearby Sharing, the "Sending by …" screen now moves on to "Accept and confirm" once the file has gone: on a Mac or iPhone when AirDrop reports the other device accepted it, on Android or Windows once Quick Share or Nearby Sharing is chosen (those systems report nothing after). If AirDrop fails or the menu is closed, it stays on "Select the other device".
- Outlined buttons and dropdowns now fill with a tint of the accent color when you point at them, instead of only changing their border.
- Copy Diagnostics now shows the exact size and a short fingerprint of each Sync Devices transfer file on both the sending and receiving device, so a wrong code can be told apart from a file that changed on the way.
- Modal action buttons now use 10px corners and semi-bold text to match the top bar and Settings buttons, Back buttons use a left arrow (←), Add AI Account and Create Group place a borderless Cancel button on the left, and tertiary modal buttons (Cancel, Back, Not Now) highlight with the accent tint on hover.
- Settings > Devices now includes the **Other Ways to Connect** switch directly inside the Devices card, **Delete All App Data** uses a borderless orange-tinted warning callout and a left-aligned Cancel button, and Sync Devices polishes its role cards, elevated step cards, green encryption shield, and AirDrop/Quick Share wording.

### Fixed (4)

- Sync Devices over Wi-Fi now works when an Android phone shows the code and an iPhone or Mac enters it. The iPhone could see the Android but never got its address back; the Android now puts its address in the name it announces, so the other device connects without that lookup. A device whose announcement is left over from a session that ended, or that has turned its Wi-Fi off, is skipped and the search goes on for its usual 10 seconds, so the sender still switches to AirDrop or Quick Share instead of stopping with "The link to the other device broke". Both devices need this version.
- After syncing, accounts on the receiving device are refreshed right away. They used to show the sending device's last results, including any errors it had at the time (such as "the connection could not be made" if it was offline), until the next refresh. Accounts are also checked again as soon as the device is back online (for example after turning Wi-Fi back on following an AirDrop or Quick Share transfer), instead of staying "Out of date" until the next scheduled refresh.

- On Android, Sync Devices now advertises link-code sessions through Android's native `NsdManager` and Apple devices prefer IPv4 during Bonjour address lookup, fixing iPhone-to-Android Wi-Fi discovery.
- On iPhone and iPad, Sync Devices transfer files now support opening in place so tapping a `.aiutpair` file in Files hands it straight to the app.

## v0.7.0 - 2026-11-24 (35 changes)

### Security (1)

- Sync Devices link codes are now 12 letters (such as KTQ MPR XDH WAB) instead of 6 digits, because the code also locks the file sent by AirDrop or Quick Share, and anyone who got a copy of that file could otherwise try every 6-digit code. Codes use capital letters only, without I, L or O, so a phone types them on one keyboard and nothing is mistaken for 1 or 0. A device with an older version can still pair over Wi-Fi with a 6-digit code from "Other ways to connect" (turned on in Settings > Sync Options), which never goes into a file.

### Added (2)

- Settings > Sync Options (under Advanced) has an "Other Ways to Connect" switch. It is off by default, which hides the "Other ways to connect" link in Sync Devices; turn it on to reach the 6-digit code for older app versions and the QR codes. While it is off, the code field ignores digits, so a stray one doesn't switch it to a 6-digit code. The choice is kept on each device.
- A new Black appearance (Settings > General > Appearance): the dark theme with pure black backgrounds, sidebar and cards instead of dark grays, which looks deeper and saves battery on OLED screens. Its text is a soft light gray instead of bright white, so it is easier on the eyes; text on colored buttons stays white.

### Improved (25)

- Sync Devices file-sending screens ("Sending by AirDrop" and "Sending by Quick Share") now display a three-step progress card, a "Why AirDrop?" / "Why Quick Share?" card, and side-by-side "Send again via ..." and "Done" buttons.
- In Sync Devices, the Enter Link Code letter boxes now match the host link code tiles, and the search countdown reads "If not found within ... seconds, AirDrop / Quick Share will be used instead."

- Sync Devices screens and discoverability prompts (Mac AirDrop popup with an amber instruction box, iPhone AirDrop note, Android Quick Share note, and link code screens) now use clearer, consistent wording.
- On Android, the Sync Devices "Allow File Access" dialog now explains why access is needed and that only Sync Devices files are opened inside a two-part card, with matching modal title and subtitle sizing.
- Dialog close (X) buttons no longer show a "Close" tooltip.

- On phones, entering a link code with the on-screen keyboard open now keeps the letter tiles at full size and shortens the vertical gaps between elements instead.
- In Sync Devices, the Enter Link Code screen now notes that if the other device isn't on the same network "it uses Quick Share" (or AirDrop on Apple devices), both before typing and during the 10-second countdown, with the method name in bold.

- On a Mac, Sync Devices transfer files now show the app's icon and the kind "AI Usage Tracker transfer file" in the share menu and in Finder, instead of a generic icon.
- In Settings, the Appearance description now reads "Choose your preferred app theme."
- When Sync Devices fails, Try Again now sits at the bottom right in place of Close, styled like Connect. The X at the top still closes the dialog.
- On iPhone and iPad, Sync Devices can now move accounts by file too, so an iPhone can sync with a device that isn't on the same network. The accounts go out as one file through the iPhone's share sheet (AirDrop, Messages, Mail, or Save to Files), and when it arrives by AirDrop, or is opened from Files or Mail, while the code shows, the app adds its accounts. As on Android, if the code finds no device on the network, the share sheet opens by itself with the file. Android phones whose Quick Share works with AirDrop (such as recent Pixels and the Galaxy S26) can send to and receive from an iPhone or Mac this way.
- In Sync Devices, the screen that shows your link code is now titled "Your Link Code".
- When you enter a link code and the other device isn't found on the network, Sync Devices now switches to AirDrop (iPhone and Mac) or Quick Share (Android and Windows) by itself once its 10-second search ends, and opens the share menu with the file of accounts. It switches only when the search itself ends without finding the device, so one that answers late still connects over Wi-Fi. While it looks, a bar counts down the seconds left. The sending screen notes that a VPN on either device can keep them from finding each other on Wi-Fi, and any other reason the search failed is shown as it is.
- Settings > Diagnostics now records each Sync Devices step: how the devices connected (link code, QR codes, or a file sent by Quick Share or AirDrop), whether the code was announced on the network and how long the other device took to find it, whether the phone was on Wi-Fi, which network interface the connection used, which transfer files were made, opened or saved, and how the sync ended, with the number of accounts added, updated and skipped or the reason it failed. Link codes, file names and account names are never recorded.
- In Sync Devices, the settings option is now called "Also Sync Settings and Layout", and its description no longer mentions the local API.
- On Android, Sync Devices no longer stops to ask you to turn on Wi-Fi. It goes straight to the link code, looks for the other device on Wi-Fi or a hotspot, and offers Quick Share when it isn't there.
- On the Usage page's 90D view, the back and forward arrows on each card now have tooltips ("Show previous 30 days" and "Show next 30 days"), lined up with the forward arrow's right edge.
- On desktop, the Compact button has moved from the top bar to the Dashboard header, beside the % Used / % Left switch, and is now labeled `Compact`.
- On desktop and Android, Sync Devices can now move accounts between devices that aren't on the same network, by AirDrop or Quick Share. After you choose Send or Receive and type the code, the sending device looks for the other one on the network; if it isn't there, it sends the accounts by itself as one small file, encrypted with the code, and when the file arrives the receiving device asks whether to add them, with an Add Accounts button. All you do is choose the other device in the share menu, tap Accept on the other side, which the system always asks for, and confirm. On a phone the dialog moves to the top of the screen while it sends, so its steps stay visible above the share sheet. On a Mac the file goes out through the share menu (AirDrop), on Windows through the share panel (Quick Share if installed), and on Android through the share sheet (Quick Share); on Linux you save it to a file. A file that arrives in Downloads is picked up by itself; on Android this needs All files access, which Sync Devices asks for once in a popup while the code shows. On a phone, the receiving screen notes where to let a device on another account share with it (in Quick Share, set "Who can share with you" to "Everyone for 10 Minutes" on Android; set AirDrop to "Everyone for 10 Minutes" on iPhone), since apps can't change it. On a Mac or Windows PC a popup explains the same, with a button to the AirDrop window (Mac) or Nearby sharing (Windows). Only a file that arrives while the code shows is used, it opens only with that code, and it is deleted once used. On the receiving device, a small link opens a file by hand if it ever isn't picked up. The app isn't offered to open any other kind of file.
- The status bar at the top of the Dashboard has larger text, on desktop and on phones. On a phone, the "Next reset" line now always sits in its own gray row under a divider, not only when a limit is running low.
- The Usage page's key (Measured, Estimated, No data, Reset) has larger text, matching the Dashboard's status bar, on desktop and on phones. On desktop the key box is now as tall as the status bar, and on narrow phones it stays on one line.
- Sync Devices takes fewer steps: after choosing Send or Receive, the receiving device shows its link code at once and the sending device asks for it. Typing the last letter connects without pressing Connect, and once connected the sending device sends straight away instead of asking "Send to the other device?". A 6-digit code for a device with an older version, and the QR code, are under "Other ways to connect", which is hidden unless you turn it on in Settings. A failed pairing now says "Pairing Failed" in the heading, with a green Try Again button.
- In Settings, the Menu Bar Labels switch description now reads "Show labels below icons in bottom bar."
- The Sync Devices link code screens have a new look: the code shows as large letter tiles in two rows, each three letters, a small gap and three more, with a bar counting down to when it expires, the code you type fills matching tiles, a pulsing dot shows while it looks for the other device, and the file transfer screens show each step with a tick as it's done.
- Error messages in dialogs (Sync Devices, Add Account, groups, alerts, Google AI Studio) now stay for 10 seconds instead of 6, and have an X in the top right corner to close them sooner.

### Fixed (6)

- On phones and tablets, dialogs (such as Sync Devices when it finishes) no longer show a purple outline around the whole dialog or around a button. That outline marks keyboard focus, and a touch screen has no Tab key to move it.
- When Sync Devices fails, the reason now stays on screen until you close it with its X, press Back or press Try Again. Before, it disappeared after 10 seconds and left "The reason is below" pointing at nothing.
- On desktop, the usage bars in compact account cards are now centered in the card, with the same space above and below. Before, they sat slightly low.
- When you type a link code, it now fills two rows of three-letter groups, matching the code on the other device.
- On the Usage page, switching between 7D, 30D and 90D no longer dims the cards for a moment; the old charts stay until the new ones are drawn.
- On Android, a phone that shares its hotspot while also connected to Wi-Fi can now enter the link code of a device that joined its hotspot. Before, pairing failed with "The link to the other device broke" unless that phone showed the code instead.

### Removed (1)

- Removed the "Received a file but nothing happened? Open it" button from the Sync Devices link code screen.

## v0.6.8 - 2026-11-22 (12 changes)

### Security (5)

- On iPhone and iPad, saved sign-ins no longer travel with an encrypted backup onto another device. The app can still refresh usage while the phone is locked.
- A device you pair with over Wi-Fi can no longer add more accounts than the number shown before the transfer. If it tries, the transfer stops and nothing is added.
- On a phone, removing an account, or deleting all local data, now forgets the provider sign-in kept inside the app. Opening sign-in in the app asks for an account again, even when there was no account left to delete. A sign-in that opened in the phone's own browser is unchanged.
- Using a saved limit reset now also asks in a system dialog. The reset is used only after that dialog is confirmed.
- Updated the `url` library to 2.5.9, which fixes a crash (RUSTSEC-2026-0592) that a specially crafted web address could cause when the app checks where a sign-in page is going.

### Improved (4)

- The option to transfer settings when pairing devices now says that it includes whether the local API is on.
- When an update skips several versions (for example, from v0.6.4 to v0.6.7), the update window now lists the changes of every release since your version (up to the 10 newest), newest first, instead of only the newest release.
- Switching the Usage page between 7D, 30D, and 90D is now smoother: the other periods load in the background, the switch responds at once, and the charts dim briefly while they redraw.
- On the Usage page, the Today summary stat now shows 0% when today has no usage yet (instead of "No data") and omits the "est." suffix.

### Fixed (3)

- When a sign-in, the Google Cloud usage setup, or an update check or download can't reach the server, the app now says so in a plain sentence ("…: the connection could not be made. Check your internet connection and try again.") instead of showing the raw request error with its web address. This also applies to the sign-in page shown in the browser.
- Tooltips across the app now appear above all cards, charts, and scroll containers and stay within the visible screen edges instead of being clipped or covered.
- When no accounts are added, the Dashboard status bar no longer shows "No upcoming reset" beside "No accounts yet".

## v0.6.7 - 2026-11-20 (5 changes)

### Improved (5)

- On phones, the Dashboard status bar now places the next-reset summary on a second line beneath the account status text and spells out "Next reset: ... in ..." like desktop so longer account names fit without clipping.
- Aligned the top spacing of the Dashboard status bar with the Usage page.
- When all accounts are healthy, the Dashboard status bar now includes the account count (for example, "All 4 accounts are healthy" or "1 account is healthy").
- When one or more accounts have a low limit, the Dashboard status bar now shows `<healthy> healthy & <low> low limit:` alongside each affected limit badge and account name above a shaded `Next reset:` row with matching text sizing across both rows.
- Saved limit resets at the bottom of account cards now appear in a full-width dark footer section separated by a top border.

## v0.6.6 - 2026-11-20 (2 changes)

### Improved (2)

- On desktop, in-app usage alert notifications now appear at the top right and stack into a single card when multiple arrive, with an expandable list to inspect or dismiss individual alerts and a "Dismiss all" button. Single alerts pause their auto-dismiss timer while hovered or focused, stacked alerts stay open until dismissed, and clicking an alert jumps to and highlights that account's card on the Dashboard (in-app alert toasts are no longer shown on Android and iOS).
- When all accounts are connected but one or more active limits are at or below the warning (30%) or critical (15%) thresholds, the Dashboard summary strip now shows the number of affected accounts (such as "1 low limit" or "2 low limits") in amber or red instead of "All accounts good".

## v0.6.5 - 2026-11-19 (12 changes)

### Security (5)

- Sign-ins and token renewals now refuse a reply with an empty token, or one that says the token lasts no time at all, a negative time, more than 90 days, or an impossibly long time, instead of saving it.
- The Google AI Studio sign-in now finishes only once, even if Google's return page is opened twice.
- An air-gap import now adds exactly the codes whose account count you were shown, once. Codes captured or changed after that check, or an import repeated with the same check, are refused and ask you to scan again.
- Cancelling a device pairing while it is still looking for the other device now stops it; it can no longer carry on starting in the background.
- Two imports from paired devices at the same moment can no longer both add the same account and save one sign-in over the other; the first one is kept.

### Fixed (7)

- A limit whose reset time has passed no longer shows its old percentage as if it were current. Account cards, compact cards and the Usage page show a dash instead, with "Reset on <date> · last seen <percent>" on full cards and "week ended" or "month ended" on the Usage page, and the sidebar and group averages leave it out until the next refresh.
- A Claude refresh whose reply holds no usage numbers no longer replaces your last numbers with empty bars; the last numbers stay, marked out of date, until a real reading arrives.
- When Antigravity asks the app to slow down, the refresh now waits the time it asked for, instead of making a second request straight away and showing empty usage.
- A Google AI Studio refresh can no longer keep going indefinitely if Google keeps sending more pages; it stops after a fixed number of pages, entries, or one minute and keeps the last usage.
- Re-adding a Google AI Studio API key, or choosing its Cloud project, no longer puts back an older Google Cloud sign-in over one the app had just renewed, which could sign the account out. Saving the chosen project could also fail; it now waits its turn properly.
- The macOS uninstaller now also removes the launch-at-startup entry.
- The macOS uninstaller no longer says everything was cleared when it could not delete some saved sign-ins from the Keychain or some files; it lists what is left and ends with an error.

## v0.6.4 - 2026-11-18 (16 changes)

### Improved (9)

- With no accounts added, the Dashboard and the Usage page now show the same small box at the top: a purple icon and "No accounts yet" in white, in place of the Dashboard's "All accounts good". On the Usage page the Connect an AI Account card sits below it, as on the Dashboard.
- On phones, the header filter pill now shows the provider name with `Accts` when filtering by a provider (for example, `Claude Accts` instead of the account card's name) and `<Group> Acct` for custom groups (such as `Work Acct`), while keeping `All Accounts` when unfiltered.
- Saved limit reset rows on account cards now use slightly more compact text sizing for the reset title and expiry date, tighter horizontal padding on the `Use…` button, and tighter spacing between the text and the button before wrapping.
- On phones, removed the left selection bar and reduced side padding on sidebar group cards so their content has more horizontal space.
- Custom group chips with multiple providers now place each icon in a corner (first top-left, second bottom-right, third bottom-left, fourth top-right).
- On cramped phone headers for custom groups, the `Group` badge now sits directly above the centered edit pen button instead of wrapping beneath the title pill.
- On phones, the usage display switcher in the header now shows `U` and `L` without `%` to leave more room for the title.
- On the Usage page, the chart legend bar now starts with a compact purple `KEY` pill and uses tighter item spacing so all legend items fit cleanly on one line.
- Removing an account now says it only removes the sign-in from this device, and that any other device you paired the account to keeps its own copy and keeps working.

### Security (6)

- If a provider ever sends back part of your sign-in token inside account details (plan, email, account id, usage labels), the app no longer saves or shows it. That refresh is skipped, the account keeps its last usage marked as out of date, and the card explains why; a sign-in or import with such details is refused.
- Copy Diagnostics no longer includes Claude limit-reset ids, reasons, or dates; the log now records only how many resets there are and whether they can be used.
- The recent-error lines in Copy Diagnostics no longer include account names, email addresses, or your computer's user folder name, and error messages from saving groups, account order, alerts, and settings no longer show that folder name either.
- Removing an account now also deletes sign-in pieces left in the system keychain by older app versions, and an upgrade that was interrupted while moving those sign-ins finishes its cleanup the next time the app reads them.
- On Android and iOS, the in-app sign-in window now only opens that sign-in's own return address on your device, and installed builds never treat a page from a development server on the local network as part of the app.
- Update checks and downloads are stricter: on desktop, an update package must be one of this app's GitHub release files, may only be redirected between GitHub's download servers, and is abandoned if it is larger than 250 MB; release information from GitHub and checksum files are no longer read if they are unexpectedly large. Provider requests also refuse to follow a redirect to an unencrypted address, and the Google AI Studio key is never sent along a redirect.

### Fixed (1)

- Google AI Studio accounts moved over from older versions keep their identity, so pairing and the duplicate-account check recognize them again.

## v0.6.3 - 2026-11-17 (9 changes)

### Improved (8)

- The Clear Usage History setting now clarifies that clearing usage history keeps Dashboard data intact.
- Saved limit reset rows on account cards now show only the reset title and expiry date, and long reset titles wrap cleanly instead of truncating.
- On phones, Dashboard and Usage now share an interactive filter pill (`All Accounts`, or `<Name> Accounts` such as `Grok Accounts` or `Work Accounts`) in the header instead of a separate funnel icon, while App Settings shows a clean, left-aligned white `App Settings` header.
- On phones, selecting an account or group in the drawer now filters the Usage page as well as the Dashboard.
- On phones, the `% U` / `% L` usage display switcher now sits at the top right of the Dashboard header beside the New group and Add account buttons instead of inside the drawer, and the Period label beside `7D` / `30D` on Usage is hidden to match.
- On phones, tapping an account card's provider icon now toggles Compact view for that card—matching desktop—and the Compact button has been removed from the mobile header.
- On desktop, the Compact toggle in the top bar is now labeled `Compact View`, and the corner chevron badge on account card provider icons has been removed.
- The sidebar sync status label now reads "All accounts last updated:" instead of "All accounts updated:".

### Fixed (1)

- In Compact view on phones, an account's plan badge (such as `SuperGrok/$30`) now uses the same purple pill styling as the expanded card instead of a small grey box.

## v0.6.2 - 2026-11-17 (26 changes)

### Added (1)

- Grok accounts can now use a saved limit reset from the account card, with the same confirmation as Claude and ChatGPT, instead of only listing it and sending you to grok.com.

### Improved (16)

- On a wide window, the time since an account card's last update is now on its Refresh button ("⟳ 8m ago"), and the rename pencil only appears while you point at the card. Clicking the account's name, not just the pencil, starts renaming it.
- The All Accounts subtitle now reads "Monitor 5-hour & 7-day limits and reset times across all your AI subscriptions."
- Each usage bar on an account card now shows its reset on one line, such as "Resets in **4h 24m** · Today, 2:29p" or "Resets in **1d 6h** · Wed, Nov 18, 4:00a". Only the countdown is bold; resets later today say Today, and later days include the weekday.
- On a wide window, the Settings page is now one centered column: the title, the line under it, and the cards share the same width, and the scrollbar sits right beside the cards instead of at the window's edge.
- A saved limit reset now shows on its account card as one compact row with what it clears, when it expires, and a Use button, instead of a purple banner you had to open first. With more than one reset, the one that expires soonest is shown and the rest are one tap away.
- Before you use a limit reset, the confirmation now names the account and how many resets it has left, and warns in an amber box what you'd actually get back from your current usage, for example that your 5-hour limit is already full so only 22% of your 7-day limit would come back. It also points out a limit that resets on its own within a day and a reset that expires within three days, and it updates if the account refreshes while it is open. The always-visible "cannot be undone" warning on the card is gone; the confirmation still says it.
- Limit resets now say "7-day" instead of "weekly" ("Clears the 5-hour and 7-day limits"), matching the rest of the app.
- On desktop, clicking an account's icon now shrinks just that card to the Compact view row, with all its usage bars and the next reset, instead of hiding everything but the lowest percentage. Clicking it again restores the full card. While Compact view is on, clicking an icon opens that one card in full, and pressing the Compact button puts every card back in the layout it picks.
- The offline (QR code) transfer no longer asks you to compare a code on both screens. The sending device shows the animated codes with a Done button, and once the receiving device has scanned every frame it asks "Add 3 accounts from the other device?" with one Add Accounts button.
- Linking two devices over Wi-Fi no longer asks you to compare a 12-character code on both screens. After the link code is entered, only the sending device asks you to press Send, and the receiving device waits for it.
- The Dashboard summary strip now shows a single compact status line on both desktop and mobile ("All accounts good" when healthy, or an interactive amber "Attention needed" bar with a count that filters to cards needing attention and folds "Show all" into the same box), paired with the next reset countdown on the right.
- On phones, when a custom group's name is too wide to share the title row with the Group badge, the Group badge now drops directly beneath the group name (centered together with the filter button) instead of hiding, and returns inline whenever there is enough room.
- On phones, the box for renaming an account now sits on the line above the plan and status badges, so it stays wide enough to read the name instead of shrinking beside them.
- Hovering over an account card's Refresh, Alerts, and rename buttons, a group's edit button, or Remove account in the card menu now fills the button in its own color with a white icon, matching the save and cancel buttons in the rename box.
- The account list in the Create Group and Edit Group dialog now shows three accounts at a time instead of four; a fourth account brings in the scrollbar.
- On phones, the red close button at the top of the accounts and groups drawer is slightly smaller, so it no longer looks larger than the filter button it replaces.

### Fixed (5)

- In Compact view on a wide window, each account row now has its Alerts button again, between Refresh and the menu.
- Pressing Escape, or the Back button on Android, now cancels renaming an account even after the name box has lost focus.
- An account card's actions menu is no longer cut off at the bottom edge of its card.
- On phones, an account card's actions menu now stops above the bottom navigation bar and opens upward when there is not enough room below, instead of running off the screen.
- In the Create Group and Edit Group dialog, the space above an error message now matches the space below it.

### Security (4)

- Linking devices over Wi-Fi now uses the six-digit link code as the secret that connects them. The code is never sent over the network, a device that doesn't know it can't reach your screen, and three wrong codes end the session so you need a new code. Both devices need this version to link.
- A device receiving accounts now takes the other device's settings and layout only when "Also Transfer Settings & Layout" is ticked on the receiving device too. Before, only the sending device's choice counted.
- On Android, the app no longer opens pairing links from other apps or websites. Linking starts only from Link Devices inside the app.
- While the animated transfer codes of an offline (air-gapped) transfer are showing, the app window is now kept out of screenshots and screen recordings on Windows, macOS, and Android. On Android the app also shows blank in the recent-apps list during that time. iPhone and iPad cannot block screenshots, so the on-screen warning still applies there.

## v0.6.1 - 2026-11-15 (3 changes)

### Fixed (3)

- On phones, the New group and Add account buttons in the Dashboard header now show their tooltips, aligned cleanly inside the screen.
- Turning Menu Bar Labels on or off in Settings now resizes the bottom navigation bar and its active purple highlight together instead of briefly overflowing the bar's border.
- On phones, an account card's actions menu now opens above the floating bottom navigation bar instead of being cut off behind it.

## v0.6.0 - 2026-11-15 (18 changes)

### Added (1)

- On phones, swiping left or right across the screen now switches between Dashboard, Usage, and Settings.

### Improved (17)

- In Settings, tapping anywhere on a toggle row now switches the setting on or off, rather than only the switch itself.
- Toggle switches in Settings now smoothly morph between the X and checkmark when switched on or off.
- In the sidebar, account counts next to each provider or group name are now displayed inside a rounded box badge.
- On phones, the floating bottom navigation pill now has a clearer border and outer contrast shadow so it stands out from content scrolling behind it.
- The highlight on a page or usage switch now slides over to the choice you pick, including Dashboard, Usage and Settings, % Used and % Left, and 7D and 30D.
- On an account card, a usage bar with nothing to show, or one whose reading is out of date, is drawn with diagonal stripes instead of a solid fill.
- On a wide window, the Dashboard, Usage and Settings switch lines up with the left edge of the account cards under it.
- Link Devices now carries the Menu Bar Labels choice along with the other settings, so the other device shows or hides the names under the bottom-bar icons the same way.
- On a wide window, Dashboard, Usage and Settings in the top bar show the same icons as the phone's bottom bar, beside each name.
- The % Left / % Used switch now puts % Used on the left and % Left on the right, in the top bar, on the Dashboard, and in the side menu. The L / U letters in the sidebar follow the same order.
- On the Usage page, an account that needs to sign in shows the same full-width red bar as an account card, with Sign in again on the right and the same corners as that button. The bar sits close under the account line.
- On an account card, the red error bar has the same space above and below it as the space between the header and the usage rows. Sign in again sits closer to the top and bottom of that bar, and its corners match the Add account button.
- On phones, an account error uses that same red bar: the message on the left and Sign in again (or Retry, or Reconnect Cloud Usage) on the right. The Updated time stays in the header.
- In Settings, Launch at Startup is now the first item under General, above Menu Bar Labels, Appearance and Account Refresh.
- On phones, with Menu Bar Labels turned off, the bottom bar is now slimmer: the buttons are 40px tall instead of 48px, and the page and pop-up messages move down to match.
- In Settings, the Device Transfer subtitle now uses an ampersand: "Sync accounts & credentials to another device securely."
- In Settings, the Menu Bar Labels switch description now reads "Show page labels below icons in bottom bar."

## v0.5.11 - 2026-11-14 (15 changes)

### Added (1)

- Settings → General has a new Menu Bar Labels switch, shown on phones and narrow windows. Turn it off to hide the Dashboard, Usage and Settings names in the bottom bar and show the icons only.

### Improved (14)

- On phones, the Signed out pill (and Out of date, Refresh failed and the other status pills) on an account card now looks like the desktop one: a rounded pill with a dot and the label in sentence case, instead of small uppercase text in a boxy badge.
- On phones, the bar with Dashboard, Usage and Settings is no longer a solid purple strip across the bottom of the screen. It is now a neutral rounded bar that floats above the page, centered, with the current page on a purple pill. The page scrolls behind it, in both themes.
- On phones, the button that opens the list of accounts and groups is now a filter (funnel) icon in place of the three-line menu icon, since that list filters the page and the pages themselves are in the bottom bar.
- Healthy usage percentages are no longer green. In the sidebar, on a collapsed account card and in the Usage page totals, a healthy number is now plain text (white in the dark theme, near-black in the light theme), the same as on the account cards. Amber and red still mark a limit that is running low, on the number and its bar together. The Next reset countdown stays green.
- The dot beside "All accounts updated" in the sidebar now matches the dots on the rows above it: red when an account is signed out, amber when an account is out of date or its last refresh failed, and green only when every account is updating. It used to stay green while an account was signed out.
- On phones, the Dashboard header now has icon-only New group and Add account buttons at the top right, the same size and shape as the menu button. The side menu no longer has its own Account and Group buttons, on phones or desktop: add from the Dashboard header on a phone, or the top bar on a wide window. On a custom group's page, the Group pill and the edit pen stay on the same line as the group's name.
- On phones, the % Left / % Used switch has moved from the Dashboard header to the bottom of the side menu, full width just above the sync status, so it is there on every page and stays in view while the list scrolls.
- On phone-width account cards, the "Re-authentication required" message and its Sign in (or Retry) button now sit on a line below the Signed out badge, plan pill and menu button, and the "Updated … ago" line is back above them.
- In the sidebar, the space above and below the Accounts and Groups headings is 4px instead of 7px.
- The trash icon is gone from the header of a group. To delete a group, use Edit Group.
- On phones, a group's page keeps the Group pill and the edit pen on the same line as the group's name, with about 6px around them, so a name like "Work Accounts" fits in full.
- On phones, if a group's name is too long to fit beside the Group pill, the edit pen and the add buttons, the Group pill is hidden so the name keeps its space. It comes back when the name fits again.
- On the Usage page, the re-authentication notice and its Sign in button are smaller to match the card text. Both Sign in buttons now have the same 6px corners and purple fill, hover and pressed colours as the Sync Devices button.
- Close buttons are no longer solid red until you use them. In the dark theme a dialog's ✕ is now outlined in grey, the same as in the light theme. On phones, the ✕ that closes the side menu looks like the menu button it replaces, in both themes, and is 40px instead of 36px. Both still turn red when you hover over, focus or press them.

## v0.5.10 - 2026-11-12 (12 changes)

### Added (2)

- New keyboard shortcuts go straight to a page: ⌘1 / Ctrl+1 for the Dashboard, ⌘2 / Ctrl+2 for Usage and ⌘3 / Ctrl+3 for Settings.
- ⌘S / Ctrl+S now steps through the Dashboard, Usage and Settings pages, and round to the Dashboard again.

### Improved (8)

- On phones, the menu button is 40px tall instead of 36px, and the Dashboard's % Left / % Used switch and the Usage page's 7D / 30D switch grow to match it. The header is 4px taller, with the same space above and below.
- On the Usage page, an account card's plan and reset line now sits under its name, with the model name (such as Gemini Models) on the line below.
- On the Usage page, the gap between "used this week" and the weekly percentages above the chart is smaller.
- The tip about dragging cards to reorder them now goes away separately on the Dashboard and the Usage page. Moving a card, or a sidebar group while on a page, removes it only from that page. Moving a sidebar group from Settings removes neither.
- On desktop account cards, the space below each usage progress bar is now 4px, the same as above it.
- On account cards, the line between the account name and the usage meters is gone, and the meters start closer to the name. On phones, the space from the provider icon to the first meter is the same as between meters. When Limit resets is open, the line under its pill is gone too, and the list starts closer to the pill.
- ⌘, / Ctrl+, now only opens Settings, the same as ⌘3 / Ctrl+3, instead of also going back to the page you came from. The shortcuts list in Settings shows both keys on one line.
- On desktop account cards, the visible space from the provider icon to the first usage row and between usage rows is about 28px, and the card has 16px of padding above the name and below the last row.

### Removed (1)

- The ⌘D / Ctrl+D and ⌘U / Ctrl+U shortcuts are gone. Use ⌘1 / Ctrl+1 for the Dashboard and ⌘2 / Ctrl+2 for Usage.

### Fixed (1)

- The "Connect an AI Account" box on the Usage page now sits at the same height as on the Dashboard, on phones and on wide windows.

## v0.5.9 - 2026-11-11 (29 changes)

### Added (1)

- Account cards list a provider's saved limit resets when that account has one. Open Limit resets to see what each one clears and when it expires. Claude and ChatGPT accounts can use one after a confirmation. Grok accounts list theirs, and redeeming stays on grok.com.

### Improved (26)

- On desktop account cards, the spacing above each usage progress bar is adjusted to 4px, visually balancing the top gap with the 6px space below the bar.
- On an open Limit resets row, the space under the pill matches the space above it.
- Hovering the Limit resets row brightens the pill like Add account and turns the chevron the same colour as the Advanced chevron in Settings.
- At the bottom of the sidebar, there is 16px above "All accounts updated" and 16px below the elapsed time.
- On account cards, the space under the Limit resets pill is 19px, the same as the space above the provider icon.
- On account cards, the Use button on a limit reset turns red when hovered.
- Under Limit resets, the note is a pill in the same purple as the plan chip and reads "Warning: This reset action cannot be undone!"
- Signed-out accounts now display "Re-authentication required" as their error message instead of "authentication is required".
- On account cards, saved limit resets appear as a pill in the same purple as the Add account button. It reads "You have 2 available Limit Resets," and the number matches how many that account has.
- Antigravity account cards and Usage charts now label Gemini 4 Carbon as "Carbon" and "Carbon Models", matching Argon.
- Claude account cards now display the dedicated 7-day Fable limit ("7-day Fable") when returned by Anthropic for accounts with Fable access.
- The sync status at the bottom of the sidebar now reads "All accounts updated:" instead of "All accounts synced:".
- On the Usage page, each reset line shows how full that week was, just above the line.
- On the Usage page, a day's tooltip says how much was used, such as "Nov 1: 63% used". An estimated day adds "Estimated bc data didn't refresh" and, on the next line, "for part of this day".
- In Usage Notifications, the limits are named "5-Hour Limit", "7-Day Limit", and "30-Day Limit", and on phones "Limit" always sits on its own line below the window duration. The threshold menu is only as wide as its options, a hovered option highlights the whole row, and the check mark has the same space on both sides.
- On the Usage page, an empty account list offers the same choices as the Dashboard — Claude, Antigravity, ChatGPT, Grok, Other, and Link Devices — instead of one Add account button. "No accounts yet" has equal space above and below it, and the picker starts at the same height as on the Dashboard. The Usage page describes it as "Add an account to see how much of its weekly limit you use each day." The Dashboard describes it as "Add an account to begin monitoring its usage limits."

- On the Usage page, the provider icon, account name, and total usage percentage align at the top of the card header with the period label below the percentage, giving the email and date/time details lines full width extending up to the percentage without premature truncation or wrapping, and keeping tight spacing above plan and model details.
- The keyboard shortcut to show the Dashboard page is now ⌘D / Ctrl+D (labeled "Show the Dashboard page"), and Add an account now additionally supports ⌘A / Ctrl+A alongside ⌘N / Ctrl+N.
- On phones, the Usage card icon size and padding now match the right edge symmetrically so content aligns evenly across both sides of the card.
- In the sidebar, the alert dot now aligns directly next to the provider name on the left instead of floating over the icon.
- On phones, the sidebar list's left padding now matches the right padding so cards sit evenly within the drawer.
- On phones, account error messages and retry actions replace the timestamp in the header instead of rendering a separate banner below it.
- Sidebar meter progress bars now display the same purple gradient as account cards for healthy quota levels.
- On phones, the % Left / % Used switch now appears only on the All Accounts page, keeping individual provider pages clean.
- In the sidebar, an empty Accounts list says "No accounts yet", the same way an empty Groups list says "No groups yet".
- On phones, the Dashboard's % Left / % Used switch matches the Usage page's 7D / 30D switch: the same height, rounded track, and inset selected option.

### Fixed (2)

- A closed Limit resets row no longer draws a line under the label. The card edge is the bottom of that row. The line comes back when the list is open, between the label and the resets.
- On the Usage page, reset lines are the reset times the provider recorded. A weekly limit also shows the one week before its latest reset when that week was not recorded. Older resets are not guessed, and a usage drop does not add a line.

## v0.5.8 - 2026-11-08 (48 changes)

### Added (1)

- In the sidebar, a row now shows a red dot and "Sign-in needed" when one of its accounts must sign in again, and an amber dot when an account's usage is out of date, instead of looking the same as a provider with no data.

### Improved (35)

- The active top bar page tab, Sync Devices, Check Now, and the Add Account buttons now use pure white text and icons, and the sidebar Add Account plus icon matches the top bar's bold stroke.
- Dropdown labels and unselected menu options across Settings and modals, as well as the group modal's selected account count, now match the off-white font color of ghost buttons.
- On desktop, the account name and email on account cards are now vertically centered relative to the provider icon and action buttons.
- On the Usage page, provider icons now match the 28px size of Dashboard account cards and vertically center with the drag reorder grip.
- In the Usage Notifications modal, the provider name stands out in bold white, quota rows on phones stay on a single line without a divider line matching desktop, and limits are labeled 5-HOUR, 7-DAY, and 30-DAY without repeating the quota period note.
- On phones, the sidebar's Account and Group buttons have 10px corners and a larger, bolder label, like the desktop top bar's.
- On desktop, the top bar's page switch and its Group and Account buttons are now 44px tall, the same as the Settings page's buttons, with the page tabs grown to match and the same padding and edge as those buttons.
- Buttons on the Settings page and in the Paseo Bridge window now have 10px corners and slightly bolder text, matching the top bar's Group and Account buttons. In the dark theme, the ghost Settings buttons and the Group buttons in the top bar and sidebar use an off-white label.
- In Settings, Check Now is green like the Update button it turns into, as is Regenerate in the Paseo Bridge window, and "Version X available" shows an amber dot instead of a red one, since a new version is not an error.
- The sync status at the bottom of the sidebar now reads "All accounts synced:" with the time in bold white on the line under it, a larger status dot that turns amber when some accounts are out of date, and both lines lined up and centred beside Refresh all. The separate "accounts out of date" note is gone: the sidebar rows, the Action needed card and each account card already flag those accounts.
- On iPhone, the app now opens with its icon centred on black, the same startup screen as Android, instead of a blank screen.
- The sidebar's Refresh all button now has the same grey outline as the other buttons, and the Group buttons in the sidebar and the top bar now use the same dark fill and white icon and text as Refresh all and the Settings page's buttons. The phone's menu button uses the same grey outline and dark fill too.
- On phones, the sidebar's resize dots now sit midway between the list's scroll bar and the sidebar edge, instead of touching the scroll bar.
- The first page in the top bar and the phone bottom bar is now called "Dashboard" instead of "Accounts", its tooltip reads "View all your AI accounts, their limits, and reset times", and its subtitle now names weekly and session limits.
- On desktop, the top bar's add buttons now read "Group" and "Account" beside their icons, matching the phone sidebar.
- On desktop, "Accounts synced …" and the Refresh all button now sit at the bottom of the sidebar, as on phones, instead of in the top bar, below a line that separates them from the account list.
- The New group buttons in the top bar and the sidebar now show stacked layers with a plus, instead of a person with a plus that read as "invite someone".
- A signed-out account card now shows one message with a single "Sign in again" button (or "Reconnect Cloud Usage" for Google AI Studio), and its empty usage area says "Usage appears after you sign in."
- Account card status chips now say what is wrong: "Signed out", "Out of date" (with the Refresh button highlighted) or "Refresh failed", instead of "Auth needed" and "Action needed". A failed refresh's message now has a Retry button beside it.
- On phones, the menu and close buttons, the sidebar's Account and Group buttons, the rename pen and the % Left / % Used switch now have larger tap areas.
- On phones, the switch beside the page title now reads "% Left / % Used" instead of "L / U", and moves to its own line when a long group name leaves no room.
- In the sidebar, the 5H / 7D labels above each meter are slightly larger and easier to read.
- In Settings, the account update interval setting is now labeled "Account Refresh".
- In the device sync modal, the kicker is now "Sync devices over local network", the title heading is scaled to fit on one line on phones, and the settings toggle is labeled "Also Transfer Settings & Layout".
- In Settings, the device pairing button is now labeled "Sync Devices".
- Subheaders under the Accounts, Usage, and Settings page titles now clearly describe what each page monitors and manages.
- On desktop, the tooltips on the Accounts, Usage, and Settings switch buttons now describe each page in detail and align to the switch's left edge, and the % Left display mode tooltip now extends all the way to the right edge matching % Used.
- On the Usage page, each card's total now says what it measures ("used this week" under the percentage), so it is no longer mistaken for the amount left.
- In the sidebar, when a narrow width causes meter pairs to stack into two lines (such as for Grok's 7D limits), all provider rows now stack their meters into two lines uniformly.
- In the sidebar, group rows for accounts with monthly limits (such as ChatGPT Free) now label the second meter "30D" instead of "7D", matching the dashboard.
- In the sidebar, Grok rows now label their two limits "7D Bot" and "7D Grok" instead of "GROKBOT" and "GROK", matching the dashboard.
- On Grok account cards, the GrokBot limit is now labeled "Bot" to avoid repeating the provider name.
- On the Accounts page, the Next reset card now names the model after the limit for Antigravity ("5H Gemini Antigravity", with Other or Argon) and for the Grok Bot limit ("7D Bot Grok"); the plain Grok limit still reads "7D Grok".
- On mobile, the sidebar's account and group cards now sit closer to the left edge, with the provider icon and the right padding matching, and the cards' right edge moved closer to the resize dots.
- Antigravity now uses Google's official full-color Antigravity icon. Google AI Studio still uses the Google G.

### Fixed (10)

- Tooltips on the Dashboard, Usage, and Settings switch buttons now anchor individually (left, center, and right), preventing adjacent tooltips from overlapping.
- Checkboxes in device sync, Google AI Studio, and usage alert settings now use the app's solid purple theme across all browsers, replacing washed-out platform accent colors.
- In Settings, selected items in the Appearance and Account Refresh dropdowns now highlight in purple matching modal dropdowns.
- Sidebar rows no longer squeeze together and overlap when the list is longer than the window; the list scrolls instead.
- The Paseo Bridge window no longer stays on "Loading…" forever when its details can't be loaded; it shows why, with a Retry button.
- On desktop, the Accounts page now shows its loading placeholder instead of a blank page while accounts load.
- Keyboard focus is now visible on the account card's logo, the phone menu and close buttons, dialog close buttons and the account card menu's items.
- On phones, the Action Needed card's "Requires action" text no longer runs under the count.
- Usage percentages in the sidebar, on account cards and on the Usage page are easier to read: the red in the dark theme and the green and amber in the light theme now meet accessible contrast.
- Dragging a row in the sidebar now reorders the accounts on the Accounts and Usage pages immediately, together with the sidebar.

### Removed (2)

- Sidebar group rows no longer show a "Group" pill, since they already sit under the Groups heading.
- On mobile, account cards no longer show the percentage pill when collapsed.

## v0.5.7 - 2026-11-05 (51 changes)

### Added (3)

- On the Usage page, cards can now be pressed and dragged to reorder them, keeping their order in sync across the Usage page, the All Accounts page, and the sidebar.
- On the Usage page, the reorder hint ("Press & drag a card below or in the sidebar to reorder") is shown for the first two sessions.
- On custom account group pages, a red trashcan button next to the group edit pen allows deleting the group directly from the header.

### Improved (30)

- Tooltips on both the Left / Used and 7D / 30D segmented switches are now right-aligned when hovering over either option to prevent running off the viewport edge.
- On desktop, the display mode switch on the Accounts page now labels its options "% Left" and "% Used" for clearer clarity.
- On mobile, refined the spacing above and below account card progress bars to 4px for a more compact and balanced metric layout.
- On mobile, the account card dropdown menu now matches desktop by offering Collapse/Expand and Rename directly below Move (followed by Refresh and Notifications), a separator line before Remove, and styling the Remove action in the matching coral red tone.

- In the sidebar, thin separators are now shown between accounts and between groups whenever a section has two or more rows, remaining visible during drag reordering, with each card evenly centered between its adjacent separators.
- On mobile, refined spacing on account card usage metrics with an 11px top padding, 13px row gap, and 16px bottom padding to optically balance spacing around the separator, between rows, and to the card edge.
- The sidebar's group button now matches the top bar's group button color and hover behavior, using the muted-bright token and brightening to primary text on hover.
- On mobile, the sidebar's add buttons now say "Account" and "Group" beside their icons, and account cards no longer show the green status dot, as on desktop.
- On desktop, the App Settings page now has a subtitle under its title, "Customize app preferences and settings.", like the Accounts and Usage pages.
- On mobile, account cards now look like the desktop ones (same icon, tinted pen, plan pill, divider and usage rows with the reset time and date), with Refresh and Alerts still in the menu and "Updated ..." above the menu button.
- On desktop, the sidebar's default width now lines the right edge of its cards up with the right edge of the Accounts / Usage / Settings switch, and double-clicking the sidebar's resize handle returns to that width.
- On desktop, the top bar no longer shows the app icon and name; its Accounts / Usage / Settings switch now lines up with the sidebar's provider icons.
- On mobile, the sidebar now matches the desktop one: the Account and Group buttons moved from the top into the Accounts and Groups headers, and the L / U switch moved to the top right of the Accounts page header, beside the title.
- On desktop, the Left / Used switch (now at the top right of the Accounts page header, labeled "Show") and the Usage page's 7D / 30D switch now share one look (a purple selected option that brightens on hover, and a border that turns purple on hover, like the Accounts / Usage / Settings switch), and the pen beside a group's name matches the account cards' pen.
- Moving a provider in the sidebar's Accounts list now moves all of its accounts on the All Accounts page, including accounts that are also in a group, and dragging cards on that page reorders the Accounts list to match. Groups keep their own order.
- In the sidebar, an account you add to a group now stays under its provider in Accounts too, and its provider keeps a row even when all of its accounts are in groups.
- On desktop and mobile, the usage bars on account cards now use the same purple gradient as the sidebar bars at every level; the percentage still turns amber or red as the limit runs low.
- The sidebar now lists accounts and groups under their own headers, each with its add button on a wide window. Rows are flat, and every row shows its 5H and 7D (or Grok Bot and Grok) limits as two labeled bars on one purple gradient, with the percentage colored by how much is left. The drag handle appears on hover, and a row can only be dragged within its own section.
- The Next reset card now says which limit resets next before the account's name, such as "5H Claude" or "7D Grok".
- On desktop, widening the sidebar or narrowing the window now stops before account cards run out of room, so a card's plan and buttons stay on one line with its name.
- In Settings, the dropdowns and outlined buttons now have the same gray border as a switch that is off, turning purple on hover.
- On desktop, a bar across the top of the window now holds the Accounts, Usage and Settings pages, the sync status, Refresh all, and the Add account and new group buttons; the sidebar keeps the account and group list.
- On desktop, account cards show the plan chip (and a status chip when an account needs attention), with Refresh and Alerts buttons and a menu (the chevron, as on mobile) for Move up, Move down, Collapse, Rename and Remove.
- On desktop, the pen next to an account's name has the same purple tint, border and hover as the card's menu button.
- On desktop, each usage limit on an account card shows its window and name beside a larger percentage, with the time until reset and the reset date under the bar.

### Fixed (23)

- In the sidebar, progress bars now turn amber at 30% or less and red at 15% or less remaining, and alert text colors now match the red and amber on the All Accounts page.
- On account cards, progress bars now turn amber at 30% or less and red at 15% or less remaining, matching the percentage text tone instead of staying purple.
- On mobile, the sidebar's default width is now wide enough for "GROKBOT 100%" to stay on one line next to "GROK 100%". On a phone too narrow for both, the two meters stack instead of overflowing the card.
- On mobile, a group's page header now shows the same rounded "Group" pill and tinted edit pen as on desktop, instead of a small uppercase badge and a solid purple pen.
- On desktop, the Usage page now leaves the same space under its header divider as the Accounts page, so the first card no longer sits on the divider.
- An account card's actions menu now closes when you click another card or the sidebar, not only elsewhere on the page.
- The Google (Antigravity) icon is now the same size as the other providers' icons instead of slightly smaller.
- In Settings, switches that are on are now the same size as switches that are off.
- A rate-limit message now says to retry after at most 60 minutes, which is as long as the app waits.
- In Settings, the Appearance dropdown now follows the same styling, chevron spacing, and menu alignment as the Account Updates dropdown.
- Rate limit responses with a Retry-After header are now honored across all providers (Antigravity, Google AI Studio, Grok, and OpenCode Go).
- Usage percentage values that are non-numeric or infinite (such as "NaN" or "Infinity") are now rejected instead of being saved as live snapshots.
- In Settings on the light theme, toggle switches now have a lighter track and knob and a clearly visible outline when off.
- A failed account save or rename on disk no longer leaves in-memory state modified until restart.
- On the Usage page, weekly reset marker dashed lines are now consistently purple across the full chart height instead of turning black at the bottom.
- On mobile, spacing between the bottom navigation bar and page content on Accounts, Usage, and Settings now matches the 10-pixel gap under the header.
- In Settings, the gap above the General heading now matches the spacing above Updates, Devices, and Advanced.
- On Android, multiple alerts that fire in the same refresh now receive unique notification IDs instead of overwriting each other in the notification tray.
- Overlapping app update checks now keep the newest result and keep the checking state busy until the latest check settles.
- Toggling the local API on or off is no longer overwritten by an in-flight background dashboard refresh.
- Alert notifications for usage windows without a reset time no longer repeat on every refresh while remaining under the threshold.
- Rapidly clicking the Connect or Retry button when adding an account no longer triggers an in-progress collision that cancels the starting sign-in.
- Launch no longer runs two account refresh waves back-to-back, halving startup network requests.

## v0.5.6 - 2026-11-01 (14 changes)

### Improved (11)

- On the All Accounts page, the reorder hint says "Press & drag a card below or in the sidebar to reorder".
- In Settings, the X on an off switch is the same size as the check on an on switch.
- The bar along the bottom lists Accounts, then Usage, then Settings, on the phone and on Windows and macOS.
- The iPhone and iPad download on a release is named `AI Usage Tracker_<version>.ipa`, including the version the way the other installers do.
- On the Usage page, switching between 7 days and 30 days keeps the chart on screen. A period you have already opened comes back at once.
- On the Usage page, the 7-day chart is the same height as the 30-day chart.
- On the Usage page, the plan and reset line and Antigravity model family labels under card titles are 11 pixels, matching the size of the account email beside the provider name.
- In Settings, the on/off switches stay 48 pixels wide. On the desktop they are 24 pixels tall, and on a phone they are 28.
- On the All Accounts page and the Add Account dialog, the headings "Connect an AI Provider Account" and "Add AI Provider Account" are now "Connect an AI Account" and "Add AI Account".
- On the Usage page, the provider name and account email are slightly smaller so they fit on one line, with the name still a step larger than the email.
- Settings switches now clearly differentiate the off state like Pixel phones: a muted gray knob with a cut-out X mark and subtle track outline when off, contrasting with the bright white knob and purple fill when on.

### Fixed (2)

- On the Usage page, the 30-day view no longer shows the "No weekly limit" card. That card stays on the 7-day view, where it points you to 30D.
- In Settings, tapping switches on mobile no longer triggers or sticks in the lighter purple hover color meant for desktop pointer devices.

### Security (1)

- Desktop updates no longer install an older release that a changed update listing describes as a newer version.

## v0.5.5 - 2026-10-29 (4 changes)

### Improved (3)

- On the Usage page, hovering over a reset line shows the exact calendar date with the time (e.g. "Weekly reset · Oct 25 @ 4:00a"), matching the date format under card titles and making time changes like Daylight Saving Time clear.
- On the Usage page, each date under the 30-day chart has a tick on the bar it names, so the first day, the days partway across, and Today line up with their days.
- Settings switches show a checkmark in the knob when on and an X when off.

### Fixed (1)

- On the Usage page, a reset line is a single dash: purple above and beside a bar, and black where it crosses the bar.

## v0.5.4 - 2026-10-25 (15 changes)

### Added (3)

- On iPhone, usage now also refreshes in the background while the app is closed, whenever iOS allows it. iOS decides when, usually a few times a day rather than on a fixed schedule, and not at all with Low Power Mode or Background App Refresh turned off. Saved sign-ins stay readable while the phone is locked so these refreshes can use them.
- On Android, usage now refreshes in the background about every 15 minutes while the app is closed (whenever the phone is online), following your refresh interval in Settings if it is longer, so the Usage page has no gaps and limit alerts arrive without opening the app. Android may delay runs when the battery is low or the phone is idle.
- On the Usage page, pulling down from the top on mobile now refreshes usage across all accounts and reloads the charts, matching the dashboard's pull-to-refresh gesture.

### Improved (6)

- The app reopens on the page you last had open: Usage, Accounts, or Settings.
- On desktop and mobile, the Usage, Accounts and Settings bar at the bottom is now the app's purple, matching the title bar, in both dark and light mode. The current page is bright white with a bar along the top edge, and the other two are a softer white that stays readable on the purple. On Android the space below the labels matches the space above the icons, measured to the gesture handle with swipe navigation, or to the buttons with three-button navigation.
- On the Usage page, every card shows the provider name at the title size and the account email beside it in the smaller gray type used on Accounts. An Antigravity card also shows only the model family on the next line: Gemini Models, Claude & GPT Models, or Argon Models.
- On the Usage page, the plan and reset line under each card title, such as "Pro/$20 · resets Nov 1 @ 2:59a", uses the same light gray as the account email.
- In Settings, "Clear Cached Usage" is renamed to "Refresh Usage" with a Refresh button, "Delete All Local Data" is renamed to "Delete Local App Data", and the descriptions for Refresh Usage, Clear Usage History, and Delete Local App Data have been clarified.
- In Settings, Refresh Usage, Clear Usage History, and Delete Local App Data are in Advanced, above Diagnostics.

### Fixed (6)

- On the Usage page, weekly and monthly reset lines now appear on both the 7-day and 30-day views across all providers, and recurring resets are projected across earlier periods even before usage history was recorded.
- On the Usage, Accounts, and Settings pages, leaving for another page and coming back returns you to the same place on the page.
- On the Usage page, accounts with 0% usage no longer show phantom weekly reset lines on the 30-day chart when their provider reports a sliding reset time.
- On Android and iOS, Settings no longer shows the "Launch at Startup" switch, because neither system lets an app open itself when the phone starts.
- On a phone, scrolling to the end of a page keeps the last rows above the Usage, Accounts and Settings bar. On Android the page also sits below the status bar and above the system navigation bar.
- Account cards with three or more rows of limits (such as Antigravity with Gemini, Other, and Argon) now keep uniform vertical spacing across all rows, so the gap above subsequent limits matches the gap above earlier ones.

## v0.5.3 - 2026-10-24 (9 changes)

### Fixed (1)

- On the Usage page, scrolling ends at the usage cards.

### Added (5)

- Settings now has a Data section. "Clear Cached Usage" removes the stored usage numbers but keeps your accounts and sign-ins, then loads fresh usage right away.
- "Delete All Local Data" in the new Data section removes every account and saved sign-in, groups, alert settings, usage history and app settings from the device, after you confirm. Your provider accounts are not affected and other linked devices keep their own copies.
- A new Usage page charts how much of each account's weekly limit you used on each of the last 7 or 30 days, on a percent scale that steps by 5, 10 or 20 percent to fit the busiest day, with a dashed line at every weekly reset on the 30-day view. Days when the app was not refreshing show as missing instead of zero, partly estimated days are marked, and accounts without a weekly limit say so. An account with only a monthly limit, such as ChatGPT Free, shows its monthly usage on the 30-day view. History builds up from the next refresh onward.
- On phones and narrow windows, a bottom bar switches between Usage, Accounts and Settings, so the Settings button is no longer in the sidebar. On wider windows, Usage, Accounts and Settings sit together at the bottom of the sidebar, above the sync status, and Ctrl+U opens Usage while Ctrl+A opens Accounts (⌘U and ⌘A on macOS). Ctrl+A no longer opens the Add Account dialog; Ctrl+N still does.
- "Clear Usage History" in Settings now removes the recorded daily usage while keeping your accounts, sign-ins and current usage.

### Improved (3)

- On Antigravity account cards, the Gemini 4 Argon limit is labeled Argon.
- On the Usage page, the Today label under the 7-day chart and the weekly reset dashes on the 30-day chart use the same purple as the current page link.
- The Settings shortcut (Ctrl+, or ⌘,) now returns to the page you opened Settings from, such as Usage, instead of always going back to Accounts.

## v0.5.2 - 2026-10-23 (4 changes)

### Fixed (3)

- On Android, signing in to Claude, ChatGPT or Antigravity now opens the sign-in page in a browser tab over the app (Chrome, or your default browser when it supports this) instead of inside the app, so "Continue with Google" no longer fails with "This browser or app may not be secure" or a "400. That's an error" page. The "Account connected" page in the tab counts down from 5 and has the red X in the corner, which returns to the app straight away; the app comes back by itself when the countdown ends. Closing the tab returns you to the app without signing in. For Claude and ChatGPT the tab is a private one that starts signed out (Chrome 136 or newer), so "Continue with Google" asks which account to use instead of reusing your browser's. Antigravity's tab shares your browser's sign-ins and shows Google's account chooser with "Use another account". With a browser that has no private tabs, Claude and ChatGPT use your browser's sign-ins: if one goes straight to an account you don't want, use "Switch account" on its page, or sign out of it in your browser. Grok and OpenCode still sign in inside the app.
- Antigravity accounts now show the separate Gemini 4 Argon weekly limit. Google only sends that group to clients that identify as the Antigravity App, so the app now identifies itself the same way when it asks for usage limits.
- Aligned the group view header and horizontal divider line to match provider account views, preventing the group badge and edit button from inflating header height and pushing the divider downward.

### Improved (1)

- Centered the update progress bar and status label symmetrically between the content divider and the action buttons in the release notes update modal.

## v0.5.1 - 2026-10-22 (3 changes)

### Fixed (1)

- Anchored the `L / U` usage display toggle tooltips to the left edge of the toggle when wrapped onto a second line, preventing them from clipping past the left edge of the sidebar.

### Improved (2)

- On mobile, the sidebar drawer opens wide enough by default for the `L / U` toggle to stay on the same line as the Account and Group buttons and for the sync status to fit on one line, matching desktop.
- Snugged the horizontal padding on account card usage limit pills from 10px to 8px for a tighter, cleaner capsule fit.

## v0.5.0 - 2026-10-21 (2 changes)

### Added (1)

- On Android and iPhone/iPad, the "Account connected" screen now has a red X in the top-right corner that returns to the dashboard straight away, like swiping back.

### Improved (1)

- On account cards, each usage limit now has a colored pill-shaped chip with rounded corners (such as `5H LIMIT`, `7D LIMIT`, and `30D LIMIT`) that names the provider or model, such as `7D LIMIT · Claude`, `30D LIMIT · ChatGPT` and `7D LIMIT · GrokBot`. The reset countdown sits above the bar and the percentage to the right of it.

## v0.4.10 - 2026-10-20 (9 changes)

### Added (1)

- A standalone macOS uninstaller script (`scripts/uninstall-macos.sh` or `npm run uninstall:macos`) that completely removes application data, preferences, temporary sign-in profiles, and saved Apple Keychain credentials, and optionally deletes the application bundle.

### Improved (2)

- On Windows and macOS, the Google sign-in window that opens from "Continue with Google" on Claude's sign-in page is now as tall as the Claude window and lines up with its top, instead of opening at a fixed, taller size.
- The sidebar opens wide enough for "Accounts synced just now" to stay on one line, and double-clicking its resize handle returns to that width. Narrower than the Account, Group, and L/U row, the toggle still drops to its own line.

### Fixed (6)

- On Windows, uninstalling the app now deletes all locally stored accounts, preferences, temporary sign-in browser profiles, and Windows Credential Manager sign-ins, so reinstalling the app starts fresh.
- On iPhone and iPad, reinstalling the app after deleting it now automatically purges leftover Apple Keychain credentials from the previous installation, starting the app completely fresh.
- On Android, the "Account connected" screen after signing in to Claude, ChatGPT or Antigravity no longer freezes at 1 second. It counts down to 0 and returns to the dashboard, without having to close and reopen the app.
- On Windows, choosing "Continue with Google" on Claude's sign-in page now opens Google's sign-in window instead of a black one.
- On Windows, macOS and iPhone/iPad, clicking the "update available" notification now opens the What's new window, as it already did on Android. On Windows the click only works while the notification is still on screen, not after it has moved to the Action Center.
- On iPhone and iPad, tapping a notification after the app was fully closed no longer crashes the app. This affected the usage alerts as well as the update notice.

## v0.4.9 - 2026-10-19 (18 changes)

### Added (2)

- Cmd+A (Ctrl+A on Windows and Linux) can now be used alongside Cmd+N (Ctrl+N) to open the Add Account dialog.
- Cmd+S (Ctrl+S on Windows and Linux) can now be used alongside Cmd+, (Ctrl+,) to open the settings page, and pressing either while on Settings returns to the accounts dashboard.

### Improved (6)

- Errors in the Add Account dialog, the Paseo Bridge window, account alerts, the Google AI Studio connection, app updates and the camera scanner now say what failed in plain words, and technical failures no longer show raw text such as "Error: …". They are also included in Copy Diagnostics.
- In Settings, whether the Advanced section is expanded or collapsed is now remembered when switching between views and across app restarts.
- In the keyboard shortcuts card in Settings, the shortcut is now labeled "Switch between Settings and Dashboard page".
- The sidebar now starts wide enough for "Accounts synced 2m ago" to fit on one line until you resize it, and double-clicking its resize handle sets that width again instead of resetting it to a fixed default.
- The sidebar can now be made narrower, down to the width of the Account and Group buttons. The sync line at the bottom wraps onto centered lines ("Accounts synced", then "4m ago"), and the L / U toggle drops below the Account and Group buttons, left-aligned with the Account button, when the sidebar is narrower than its default width.
- On a phone or tablet, a tooltip stays fully visible for 2.3 seconds, then fades out and is gone at 2.5 seconds.

### Fixed (10)

- Usage alerts and the 5h / 7d / 30-day labels no longer mistake a window named "15h" for a 5-hour window or "17d" for a 7-day one, and a window whose name contains "monthly" (such as "credits_monthly") is now recognized as monthly in alerts, as it already was on the dashboard.
- Receiving an air-gap transfer that fits in a single QR code now completes instead of waiting for more codes.
- In the group editor, Grok accounts now list the same usage percentage as their card (the Grok Bot limit) instead of a different limit.
- The dashboard no longer shows older account data when two refreshes overlap and the slower, older one finishes last; it keeps showing the newest data until the next refresh.
- When linking devices, the "Transfer Complete" screen now lists any part of the transfer that couldn't be saved on the receiving device (account groups, settings, account order or usage alerts) instead of reporting a clean success.
- On Windows, opening the app no longer flashes a series of terminal windows while it protects its saved files.
- On mobile and tablet screens, the Action Needed summary card now keeps its full four-sided amber highlight border when filtering instead of having its left border cut off with dark gray.
- On mobile and touch devices, tapping the usage display toggle (L / U) in the sidebar no longer leaves the tapped button stuck in a light-purple hover highlight, keeping it in the solid default purple.
- On Android, the back gesture or back button on the "Account connected" screen now returns straight to the dashboard for every provider, instead of stepping back through the earlier sign-in pages (it only did for some providers).
- On Android, going back from the "Account connected" screen and then signing in to another provider right away no longer lets the first sign-in's countdown reset the page in the middle of the new one.

## v0.4.8 - 2026-10-18 (20 changes)

### Added (1)

- An L / U toggle at the right of the sidebar's Account and Group buttons switches every usage percentage, in the sidebar and on the dashboard, between the quota left (L) and the quota already used (U), and remembers your choice. Transferring settings to another device with Link Devices also carries the choice over.

### Fixed (4)

- Clicking Reveal in the Paseo Bridge window now shows the full bearer token instead of leaving it hidden behind dots, and the revealed token wraps onto a second line instead of being cut off with an ellipsis.
- The Delete Group button stays red while the pointer is over it.
- Remove confirmation buttons, the Clear Filter button, and account action buttons retain their intended red, amber, and green colors through hover and active states without reverting to gray or purple.
- Pressing Cmd+N or Cmd+G while in Settings no longer switches to the dashboard in the background, keeping you on Settings when you exit the modal.

### Improved (15)

- The Paseo Bridge window remembers the size you gave it when you close it or quit, and opens at that size next time. It never opens smaller than its default size, so the connection details stay fully visible.
- The Change Log View button in Settings now says it opens in your web browser.
- The Paseo Bridge window now matches the app and Settings: the same dark and light backgrounds, cards, purple page title, status badge, and text sizes, and its Reveal, Hide, and Regenerate buttons use the same solid purple style as the Link Devices button, and its Copy buttons match the Copy button in Settings.
- The sidebar Grok row now shows the Grok Bot percentage in front of the Grok percentage, instead of a dash.
- On Grok account cards, the Grok Bot limit now appears above the Grok limit.
- The Group label next to a group's title now uses the same uppercase lavender style as the Group label in the sidebar, sized to match the title.
- The pen button next to the group name and pill now shares the same solid purple fill, white icon, and responsive touch styling as the rename button on account cards across desktop and mobile.
- In Settings and the What changed window, the Check Now and Update button icons are swapped: Check Now has a circled up-arrow icon to the left of its label, and Update has a cloud-download icon.
- The Update button in Settings and in the What changed window uses a deeper, richer green background.
- In Settings and the What changed window, the Update and Check Now button padding is optically balanced between the icon and label.
- The icons inside the Link Devices, Update, and Check Now buttons use a bolder stroke matching the visual weight of their bold label text.
- In empty groups, the Edit Group button uses the solid purple primary button styling matching Check Now and Link Devices.
- In the Add Account provider menu, Google Antigravity and Google AI Studio are labeled "(Gemini)", and each provider description starts with "Link".
- In the Add Account dialog, the email hint description clarifies that entering an email allows signing in with that account instead of reusing an existing session.
- The sidebar button is renamed to "Refresh all accounts", and its keyboard shortcut is restored to Cmd+R (Ctrl+R on Windows).

## v0.4.7 - 2026-10-17 (17 changes)

### Improved (15)

- The Update button in Settings and in the What changed window has a circled up-arrow icon to the left of its label.
- The Check Now button in Settings has a cloud-download icon to the left of its label.
- Error banners (such as "Sign-in failed: Sign-in was canceled.") are as tall as their text instead of a fixed tall box, and sit below the page header so they no longer cover the menu button and title.
- On account cards, the provider button icon is now 44px with a 28px inner icon on desktop and 40px with a 26px inner icon on mobile, giving comfortable touch targets with balanced icon spacing.
- The sidebar Refresh All button is now called "Update all accounts", and its keyboard shortcut is Cmd+U (Ctrl+U on Windows) instead of Cmd+R (Ctrl+R).
- On account cards, the account name, rename button, and email sit slightly higher with padded email text, preventing font descenders (such as the "y" in Yahoo) from being cut off.
- On mobile, provider sign-in pages now display below the "Back to AI Usage Tracker" button and status bar with a matching header bar so page content is never overlapped.
- In both the dark and light themes, the active Settings button in the sidebar now has an even lighter purple circle around it.
- The reorder hint banner now displays on both desktop and mobile during the first two app launches (or until dismissed for the session), and is dismissed permanently once an account or group is reordered.
- In the Link Devices air-gap transfer screen, the Play and Pause animation button now uses the same solid purple style and filled icon as the Back button.
- In the Add Account provider menu, the descriptions for ChatGPT, Claude, and Antigravity now say "using Browser OAuth" without repeating the company names.
- Inline utility buttons (such as Select All in the group picker, air-gap playback controls, and camera retry) now use a 32px height for easier tapping.
- Action buttons in dialogs (Cancel, Save, Back, Create Group, Connect, and Delete) now use a comfortable 44px height and rounded corners, matching the Settings controls and mobile touch targets.
- The buttons in Settings (Check Now, Link Devices, View, and Copy) now use the same 44px height and rounded corners as the dropdowns, giving controls consistent touch targets and alignment across the page.
- The Usage Notifications dialog on a computer is as wide as the other dialogs instead of wider, so the threshold dropdown no longer sits far from its window's checkbox.

### Fixed (2)

- The What changed window for an update now shows the release's changes instead of "No detailed release notes were provided", and shows the publish date as a short date instead of raw timestamp text.
- In Settings, the update button stays where Check Now was when it changes to Update and the View what changed link appears. The link now sits on its own line below.

## v0.4.6 - 2026-10-16 (22 changes)

### Improved (18)

- The Account and Group buttons use the same text weight as Check Now, Link Devices, and Settings.
- Antigravity accounts now report the latest Antigravity release version to Google. The app reads the newest release number from Google's public Antigravity changelog once a day and uses it when it asks for usage limits, so new limit groups (such as the separate Gemini 4 Argon limit) appear without waiting for an app update. If the changelog cannot be read, it reports the last known-good release.

- The DASHBOARD title, the sidebar title, the Current Version label, and the email and countdown on the Account connected page now use a lighter purple, so they read clearly on the dark background.
- In the light theme, selected and hovered rows, cards, and buttons use a clean pale lavender instead of a muddy gray-purple.
- In the light theme, the Enter Link Code badge and icon use a darker blue so they are readable on the pale background.
- In the light theme, the close button on dialogs is a quiet outlined button that turns red on hover instead of a solid red block.
- In the light theme, the Action Needed card uses a clean warm tint instead of a tan gradient.
- In the light theme, the account card buttons share one quiet white style with a soft gray outline and a colored icon, instead of a mix of black, green, amber, and red outlines.
- In the dark theme, the main action buttons (Check Now, Account, Group, Create Group, Connect to Device, and the other purple buttons) use the same solid purple with a white label as the light theme.
- The account rename pen and the sidebar Settings button use the same solid purple with a white icon as the other purple buttons, in both themes.
- While it refreshes, the sidebar Refresh All button now looks like the pull-down refresh indicator: a purple icon spinning at the same speed on the raised surface, at full strength instead of dimmed.
- In the Link Devices dialogs, Back is now the solid purple default button wherever it sits next to Cancel or the camera switch, so it looks like the other main buttons.
- The Link Devices button in Settings uses the same solid purple with a white label as Check Now and the Account and Group buttons.
- Buttons, toggles, borders, glows, and links now draw from three shared purples instead of about a dozen, in both the dark and light themes, so they match each other across the app.
- On a phone, the amber Requires action line on the Action Needed card is 11px. All good on that card stays 12px.
- In the Add Account provider menu and the Create Group account list, the gap beside the scrollbar now matches the left inset on macOS too. These lists draw their own scrollbar, because the macOS app laid rows out under the system bar. Both sides still match when there is no scrollbar.
- The Create Group account list shows four accounts without a scrollbar. A fifth account brings in the scrollbar.
- The + Group tooltip in the sidebar breaks onto two lines and shrinks to the longer one, so the gap on the right matches the gap on the left.

### Fixed (4)

- Tabbing from the Settings button to the sidebar resize handle no longer slides the sidebar's account cards to the left.
- On desktop, the sidebar account cards are centered between the window edge and the sidebar divider. The extra gap on the right now appears only while the list is long enough to scroll.
- Keyboard focus now shows a clear purple ring on the sidebar account rows, Refresh All, and Settings buttons, and the selected Settings button is easy to tell apart in the light theme.
- The red Remove button in confirmation dialogs now stays red when you hover it instead of turning gray.

## v0.4.5 - 2026-10-16 (37 changes)

### Added (2)

- Grok accounts that include Grok Bot now show a separate Grok Bot 7-day limit and reset time alongside the SuperGrok weekly limit.
- On a phone, choosing Show Link Code or Enter Link Code while Wi-Fi is off now opens a prompt with a Turn On Wi-Fi button that takes you to the system Wi-Fi settings.

### Improved (12)

- The email and countdown on the Account connected page now use the same purple as the status bar and scrollbar.
- The "Account connected" page and sign-in status screens now use a pure black background and center their content vertically in the middle of the screen instead of sticking to the top of the window.
- The Link Devices button in Settings now shows the same devices icon as the empty dashboard, so both entry points look the same.
- The OpenCode email field in the Add Account dialog is now labeled "Account email (optional)" to match the other providers.
- The empty All Accounts heading now says "Connect an AI Provider Account", and the Add Account, Link Devices, and usage-alert dialogs now use title-case headings: "Add AI Provider Account", "Send or Receive Accounts", "How to Connect Devices", and "Usage Notifications".
- The Action Needed card now says "Requires action" instead of "Requires attention".
- The sidebar + Account and + Group buttons now have the same space above and below, so they sit centered between the app title and the account list.
- The sidebar + Group button tooltip now says "Group accounts to track usage in one place, like “Work” or “Personal”".
- The Update button in Settings and in the What's Changed dialog, shown when a new version is available, now uses a green background with white text.
- The Create Group dialog now always opens with the provider filter on All Providers, even if you were viewing a single provider in the sidebar.
- The sidebar All row now says "All Accounts".
- In Link Devices, the Back button now matches the Cancel button instead of using a red fill.

### Removed (2)

- The Add Account dialog no longer shows the "What happens next" walkthrough panels for OpenCode and Grok sign-ins, so the dialog is shorter.
- The Add Account dialog no longer shows the explanatory note under the OpenCode email field.

### Fixed (21)

- Antigravity accounts now show their Gemini models' weekly and 5-hour limits again. Google had stopped sending them to this app, so only the Claude & GPT limits appeared. A separate Gemini 4 Argon limit will show as its own row when Google reports one.
- On desktop, the window now opens on a black background instead of a full-window purple flash before the UI appears. The title bar stays purple.
- Scrollable lists keep a small gap from the purple scrollbar so cards and rows do not sit under it, including Settings, All Accounts, the group account picker, and dropdown menus that scroll. Short dropdowns keep the checkmark spaced from the label instead of reserving room for a scrollbar.
- Link Devices with a link code now works between an iPhone and an Android phone in both directions. The iPhone now finds and announces link codes through the system's Bonjour service, which iOS permits, instead of a network method iOS blocks for sideloaded apps.
- On a phone with mobile data on, showing a link code or QR code now offers the Wi-Fi connection instead of sometimes the mobile data connection, which the other device on the Wi-Fi could not reach.
- Error messages across all dialogs now appear at the bottom of the modal below the back button and other action buttons, disappear immediately when pressing Back or Escape, and never follow into other views when connection attempts fail. In Scan QR Code, the switch camera button is centered in the controls row aligned with the viewfinder.
- Error banners in dialogs now auto-dismiss after a few seconds instead of remaining on screen, including pairing failures that previously stayed until you left the dialog.
- On Android, using the system back gesture in the app no longer navigates back into the "Account connected" page or completed OAuth sign-in screens after the confirmation has closed.
- Transferring settings to another device with Link Devices now also carries over the Include Beta Releases update setting and the Appearance theme, so the new device matches the old one.
- In Link Devices, failure messages now explain in plain language what went wrong and what to try next instead of showing internal error text, and error messages in all dialogs have centered text with the same spacing to the bottom of the dialog.
- On desktop, provider sign-in windows now open at the full width of the main window so they cover it.
- On Android, starting a Grok sign-in when already logged into an account now clears the existing browser session so the standard sign-in screen appears instead of immediately reconnecting the previous account.
- On desktop, remembered window positions and sizes now track only the main window, preventing temporary sign-in popups from altering saved window state.
- The plus icon on the empty dashboard's Other button no longer shrinks to a dot when the button is short on space; the icon keeps its size and the label truncates instead.
- The empty dashboard's Other Provider button is now labeled Other so it fits next to Link Devices on narrow screens.
- The empty dashboard's Other and Link Devices buttons now use the same bright text color as the provider names above them instead of a dimmer gray.
- The empty dashboard's Other and Link Devices buttons now use slightly smaller text than the provider names so the buttons sit visually below the provider cards.
- The provider dropdown in the Add Account dialog no longer opens misaligned from its button inside the modal.
- On Android, dropdown menus inside dialogs (such as the provider filter in Create Group, the provider list in Add Account, and the alert threshold in Usage Notifications) now open exactly under their button instead of shifted slightly to the right.
- Dropdown lists now end flush after the last fully visible option instead of cutting off the next one, so the space below the last option matches the space above the first.
- The chevron on the Settings dropdowns (Appearance, Account Updates) now rotates smoothly when opening, matching the dropdowns in dialogs, instead of snapping between up and down.

## v0.4.4 - 2026-10-14 (28 changes)

### Improved (6)

- In Link Devices, technical failure details are replaced by plain-language messages that say what the app was doing and what to try next, and screen readers now announce each step (connecting, confirming, transferring, success) and speak failures as alerts, moving focus to the Try Again button. The send/receive choice cards no longer pretend to be page headings to assistive technology.
- Deleting an account group and discarding unsaved edits now use the same confirmation dialog as removing an account: it says exactly what is lost and what stays, and cancelling it returns to the form with your edits untouched. Focus now reliably returns to the button that opened a dialog when the dialog closes.
- Keyboard focus is now clearly visible across both themes on custom dropdowns, account cards, alert checkboxes, and summary cards.
- Custom dropdowns now announce their purpose to screen readers (such as "Theme", "Refresh interval", "Alert threshold", or "Provider") rather than only their current value, support Home and End keys to jump to the first and last options, and reliably return focus to the trigger button when closed.
- Navigating between views or selecting a different group in the sidebar now moves focus to the view's primary heading so screen readers announce the new page title and keyboard navigation begins at the main content.
- On mobile devices, compact buttons including the account card actions menu, rename buttons, group edit button, and toast and error dismiss buttons now provide comfortable touch hit areas meeting accessibility guidelines.

### Fixed (23)

- The Sign in with Google window is now taller, so the 2-step verification page fits without scrolling.
- The Paseo Bridge window now opens tall enough to show its connection details without scrolling.
- In Link Devices, a failure notice now has space above and below it, so it no longer sits on the buttons underneath.
- In Link Devices, Back is on the left when a transfer could not be prepared. Try Again is on the right.
- In Link Devices, Show Link Code, Enter Link Code, Show QR Code, and Scan QR Code now leave the same space under their description as Send, Receive, and the transfer-settings choice.
- The Advanced heading in Settings now shows its full keyboard focus ring. The left side was cut off.
- In Link Devices, the Send and Receive choices now leave the same space between their description and the bottom of the card as the transfer-settings choice.
- Settings switches, such as Launch at Startup, now show a purple focus ring when you reach them with the keyboard, matching the dropdowns and buttons on that page.
- In the light theme, usage reminder toasts, the error banner at the top, and the startup screen now use theme-aware colors, so their text is readable instead of dark-on-dark, and hovering the air-gap playback buttons no longer turns the text white on a light background.
- Clicking outside the Link Devices dialog no longer closes it while a transfer is running; previously the backdrop bypassed the busy guard that the close button and Cancel already used.
- Notification settings and the other dialogs now block every dismissal path (Escape, backdrop, close button, Cancel) while a save is in progress, instead of only some of them.
- When preparing an animated air-gap transfer fails, the dialog no longer spins "Preparing animated transfer…" forever; it now shows what went wrong with Try Again and Back options.
- On iPhone, usage reminder toasts no longer sit under the home indicator; they now respect the screen's bottom safe area like on Android.
- The camera error screen in Link Devices no longer sweeps the scan beam as if it were still scanning, and it now offers a Retry Camera button that restarts the camera.
- After a failed pairing link and other failed joins, Try Again now repeats the connection that failed instead of just returning to the connection choices.
- When the shown link code's countdown reaches zero, Link Devices now says the code expired and offers Generate New Code instead of leaving a dead code on screen.
- The Add Account dialog's backdrop now behaves like its close button: clicking outside during sign-in closes the dialog and cancels the sign-in, instead of doing nothing.
- Closing the group editor or the Add Account dialog with Escape, the backdrop, the close button, or Cancel no longer silently throws away unsaved changes; the dialog first asks whether to discard them.
- The account summary strip now shows the total account count on the Accounts card, and the Action Needed card is now a native interactive button that avoids repeating the account count in its helper text.
- The link code entry input in Link Devices is now properly named for screen readers.
- In Link Devices, the Retry Camera button in the camera permission error now leaves the same space above it as below it.
- In Settings, the Advanced keyboard focus ring now lines up with the edge of the settings cards, its label stays aligned with the other section titles, and the chevron sits as close to the ring on the right as the label does on the left, whether it points right or down.

## v0.4.3 - 2026-10-14 (20 changes)

### Added (1)

- The empty dashboard now includes a Link Devices option next to Other Provider, aligned with the provider cards, so you can sync accounts from another device without signing in again.

### Improved (10)

- On a computer, sign-in windows for Claude, ChatGPT, Grok, Antigravity, and OpenCode now open centered directly on the main AI Usage Tracker window and cover 96% of its area, and the Google sign-in popup opens centered directly on its opener instead of jumping to arbitrary positions.
- On desktop, the "Sign in with Google" window is now larger (640×800) and resizable, so all account details, terms, and action buttons fit comfortably without vertical scrolling or an overlapping scroll prompt.
- When an account is connected, usage data is now pre-fetched in the background during the five-second countdown, so account percentages and gauges appear immediately on the dashboard when returning instead of waiting for a separate refresh.
- Connecting a Grok or OpenCode account now ends on the same "Account connected" page as the other providers, with the account's email and a five-second countdown back to the app.
- In the Add Account modal, OpenCode now appears above Google AI Studio and below xAI Grok in the provider dropdown.
- Clicking Other Provider on the empty dashboard now defaults to OpenCode Go in the Add Account modal dropdown.
- The sidebar AI Usage Tracker title uses the same purple as the All Accounts title.
- On Android, the app icon fits the launcher's icon shape, whether circle or rounded square, with the whole gauge visible instead of its outer ring being cut off at the edges.
- On macOS, the app icon has the same margin as other Mac app icons, so it is no longer larger than its neighbors in the Dock, and it stays sharp on Retina displays.
- On a computer, the window title bar uses the same purple as the Android status bar, and the window title is white so it stands out.

### Fixed (8)

- On desktop, the "Sign in with Google" popup window now closes automatically when sign-in finishes, revealing the Claude authorization prompt instead of remaining open on top of it.
- The "Account connected" page now stays up for its full five-second countdown, on a computer and on a phone. It had sometimes closed with one or two seconds left, most often for Antigravity, because the app started timing before the page had appeared.
- The iPhone app opens again instead of showing only a black screen. Since v0.4.1, the app was blocking its own start page from loading on iOS.
- The iPhone app's home screen icon is the AI Usage Tracker gauge instead of the Tauri logo.
- On iPhone, signing in to Claude, ChatGPT, Antigravity, Grok, or OpenCode no longer closes the app when the sign-in page opens or when the app reads the finished sign-in.
- On a computer, the dashboard scrollbar is purple again, matching Android. A recent WebKit change had been drawing it in native gray.
- Signing in with a Google account for Claude, ChatGPT, Antigravity, or Grok no longer fails at the last step (Claude showed "There was an error logging you in"). The sign-in window was blocking the step where Google also signs the account in to YouTube.
- "Continue with Google" on the Claude sign-in page works again. On a computer, Google's sign-in opens in its own small window that closes when Claude has the result; on iPhone it opens over the app with a Close button, instead of ending on a black screen. On iPhone it also closes on its own once Claude moves to the Authorize page, instead of staying on a black screen that hides it.

### Security (1)

- On Android, a saved sign-in that the phone's secure storage couldn't encrypt is no longer used. Its account is paused, and the app asks you to retry or to remove the account and sign in again, so the new sign-in is stored encrypted. Before, such a sign-in kept working unencrypted.

## v0.4.2 - 2026-10-12 (3 changes)

### Improved (1)

- Custom groups in the sidebar now show a combined icon made from the providers of the group's first four accounts, in its order — side by side for two accounts, two stacked beside one for three, and a two-by-two grid for four or more — instead of only the first account's provider icon.

### Fixed (2)

- The update window's "What changed" list now shows the full list of changes as plain text, without the "Show more" fold markup or the "Which download should I use?" section.
- Editing a group always opens with the account filter on All Providers; a group whose accounts belong to one provider no longer hides the other providers from the picker.

## v0.4.1 - 2026-10-12 (38 changes)

### Improved (10)

- OpenCode Go account setup no longer requires entering an email address; the field is optional and the address is automatically extracted from your session when available.
- The Back button on in-app sign-in sits closer to the status bar, and its chevron is as bold as the label.
- The "Account connected" page now shows the account email in purple and includes a prominent 5-second countdown number before closing automatically, and mobile in-app sign-in views remain on the connected screen for 5 seconds before returning to the dashboard.
- The All Accounts and App Settings titles, the installed version in Settings, and the sidebar edge while you resize it now use the same purple as the usage bars.

- In Settings, the Appearance dropdown keeps a consistent width across Dark, Light, and System themes, and the dropdown menu aligns flush with the button.
- When the current version has already been released, the next scheduled release is now published as the next full version (for example 0.4.2) instead of a beta pre-release.
- Every scheduled release now includes the Windows, Android, macOS, and iOS builds, so a Thursday release is no longer missing the macOS and iOS downloads.
- Dragging a sidebar group now rearranges the account cards on the All page immediately, instead of after a short pause while the new order is saved.
- On Android, Wi-Fi only stays in its battery-hungry multicast mode while device sync is running, instead of the whole time the app is open.
- Each release's download notes now explain the security warning Windows and macOS show the first time you open the app, and how to continue.

### Fixed (12)

- The Back button now stays on Grok and OpenCode when those sign-ins continue with Google, including on the Android Google account page.
- The Back button now stays on the Antigravity sign-in page.
- In Settings, the space between the Automatic Updates title and its description matches Change Log and the other settings rows.
- Dropdown menus anywhere in the app, including the actions menu on account cards, open upward instead of downward near the bottom of the window, so no item is ever cut off.
- A usage refresh that times out while the provider is renewing an account's sign-in no longer loses the renewed sign-in, so the account no longer asks you to sign in again afterwards.
- A sign-in that finishes at the same moment it times out, is canceled, or hits an error is no longer reported as failed even though the account was added.
- Moving an account card on the All page now moves its sidebar group to match, the same way dragging a sidebar group already rearranged the All page.
- Dragging a sidebar group no longer pulls accounts that belong to a custom group out of it on the All page; they stay with their custom group.
- Links in update notes and update error messages that the app cannot open are now shown as plain text instead of links that do nothing.
- Removing an account and adding it back no longer leaves the sidebar and the All Accounts page in different orders; both now follow the same account order.
- Signing in now offers the account chooser even when you are already signed in elsewhere, so adding a second or third account signs in the intended one instead of reusing the first session. Entering the account's email address in Add Account selects it directly.
- Provider sign-in pages, including the Google account chooser, now have a Back button at the top left that returns you to the app.

### Security (16)

- The local usage API's access token check takes the same time no matter how long the presented token is, so timing cannot reveal the token's length.
- While device sync is waiting for another device, it accepts connections only on the network address shown in its QR code and join code, not on every network the computer is connected to, such as a VPN.
- On Android, a web page opened inside the app during sign-in can no longer be mistaken for the app itself when it sends requests to the app's backend.
- Android in-app updates now download only from this app's GitHub releases and install only when the update is signed by the same certificate as the installed app.
- During an Android in-app update, the downloaded installer file is no longer readable by other apps that can open APK files.
- On Android, other apps can no longer open the update dialog with text of their choosing.
- Other programs on your computer can no longer lock Paseo out of the local usage API by flooding it with requests that lack the access token.
- On Android, other apps can no longer start AI Usage Tracker by pretending the phone has just started up; on phones that used the vendor "quick boot" signal, start at boot now only follows a normal boot.
- The Android app no longer declares the "nearby Wi-Fi devices" permission, which it never used.
- Error messages no longer show file paths that include your user name.
- Sign-in error messages no longer include parts of the provider's reply.
- On Windows, start at login now runs the app by its full quoted path, so a program placed at a shorter path cannot be started in its place.
- Showing or copying the Paseo Bridge token, and starting an air-gapped transfer, now ask for confirmation in a system dialog that web content inside the app cannot answer.
- On Android and iOS, while you sign in inside the app, the app window only opens the provider's sign-in pages, so a link on those pages cannot load another site inside the app.
- Another program on your computer, or a web page, can no longer cancel a sign-in in progress or change its error message by sending a request to the app's sign-in callback.
- Device sync only waits for another device on a local network address; on a device with no local network address it now says to connect to Wi-Fi, instead of listening on a public or every available address.

## v0.4.0 - 2026-10-07 (27 changes)

### Changed (15)

- In the device sync air-gap confirmation view, the captured frame count sits above the verification heading with balanced spacing.
- On an empty dashboard, the description reads "Add an account to begin monitoring its usage limits."
- In Create Group and Edit Group, the provider filter lists providers in alphabetical order. All Providers stays at the top.
- On an empty dashboard, the space below Other Provider is half as tall, so the panel ends closer to that button.
- On a computer, the add-account window is narrower, and the create-group window is narrower still. The provider lines in those menus still stay on one line.
- The "Account connected" page shown in the browser after signing in now shows the provider's icon and name side by side, with the signed-in email on the next line. It was a bare email or just "ChatGPT", and it now looks the same for ChatGPT, Claude, Antigravity and AI Studio.
- In Settings, the space above the General, Updates, Devices and Advanced headings is a uniform 18px, including above General on mobile.
- An empty group keeps its own page, with Edit Group and Delete Group and no "Account" button. Any other empty page shows the same provider cards as the empty All page instead of an "Account" button.
- The sidebar + Account button's tooltip says "Add new account" and the + Group button's says "Combine accounts into a group to easily track usage", wrapping onto more than one line.
- The bell button on an account card says "Update account alerts" when hovered.
- Hovering the drag handle on a sidebar row or an account card says "Drag to reorder".
- SideStore can install the app on iOS 16 and later.
- On desktop, when the window is narrow enough that the Next reset card drops to its own row, the empty dashboard's OpenAI and xAI cards drop to the next row with it.
- On an empty dashboard, the button under the provider cards says "Other Provider".
- On an empty dashboard, the space above the provider icon is half as tall, so the heading and provider cards sit higher.

### Fixed (12)

- The dropdown menu button on account cards now centers its arrow inside the square on mobile and desktop.
- The Create Group provider menu stays the same width when it opens, and the selected checkmark sits apart from the provider name.
- Opening a dropdown menu no longer jumps the window it sits in.

- On iPhone, every sign-in page now has a "Back to AI Usage Tracker" button in the top-left corner, so you can leave without finishing the sign-in.
- On iPhone, "Continue with Google" on the Claude, Antigravity and OpenAI sign-in pages opens in the same screen instead of doing nothing, and the sign-in pages now see an iPhone browser.
- Signing in to ChatGPT on iPhone no longer ends with "OpenAI token exchange failed (400 Bad Request)". The sign-in result was being used twice, and a code only works once.
- Connecting Grok on iPhone no longer crashes the app on the second and later attempts. The app now reads the sign-in cookies once per check instead of four times.
- Antigravity sign-in on iPhone no longer fails the first time for the same reason as the ChatGPT error.
- When an Android update is for a different app, Settings now explains that and links to the GitHub releases page instead of saying "The update is for a different app."
- The drag handle (three dots) on a desktop account card lines up with the middle of the provider icon again, instead of sitting off to the side of it.
- Connecting Grok no longer gets stuck on "Completing sign-in" after you sign in. The sign-in window was blocking a device-verification page, which is now allowed. Blocked pages are also noted in the diagnostics log.
- Hovering Other Provider on the empty dashboard uses the same light purple as the Claude, Google, OpenAI and xAI cards, instead of a dark grey.

## v0.3.18 - 2026-10-07 (2 changes)

### Added (1)

- On iOS, turning on a usage alert asks for notification permission the first time, so alerts can be shown.

### Changed (1)

- The app now installs as com.dubba.ai.usage.tracker. An existing Android, Mac, or Windows install stays as it is, and the new copy starts without those accounts or settings.

## v0.3.17 - 2026-10-07 (15 changes)

### Changed (9)

- On desktop, the Accounts, Action Needed and Next reset summary tiles are three separate cards again, instead of one joined strip.
- The sidebar no longer shows an "Accounts" title above the account list. Its narrowest width now comes from the sync line at the bottom, so "Accounts synced" is never cut off by the refresh or settings buttons.
- On desktop account cards, the plan badge and its status dot line up with the middle of the action buttons, and the bell and remove icons sit centered in their buttons.
- On desktop, Move up and Move down are arrow buttons beside the refresh button instead of items in the card's dropdown menu. The dropdown remains on mobile.
- On desktop account cards, the refresh, notification, and remove buttons use the same green, amber, and red as those actions in the mobile dropdown menu.
- On desktop, the Move up and Move down arrow buttons use the same neutral color as the Move up and Move down items in the mobile dropdown menu, and their border matches that text color.
- The sidebar's sync line now reads "Accounts synced 9m ago" instead of "Synced all accounts 9m ago", and the time is when every account was last synced rather than when the most recent one was.
- On mobile, the sidebar's refresh and settings buttons stay pinned to the drawer's right edge, and the sidebar can shrink until the sync text meets them. Its minimum was measuring the text twice, so it stopped short and left a gap.
- On mobile, the settings button lines up with the right edge of the account cards, and the refresh and settings buttons stay on the drawer's right edge as it resizes. The gap between them is 8px.

### Added (4)

- A Refresh all button in the sidebar, next to Settings, refreshes every account without needing the keyboard shortcut. It spins while a refresh is running, and the sidebar will not shrink narrow enough to cut off the sync text beside it.
- iOS support via SideStore: added SideStore community source manifest, release workflow for unsigned IPAs, and in-app update prompts tailored for iOS sideloading. The release workflow records the IPA's exact size in the stable source on `main` and leaves pre-releases out of it.
- Automated scheduled releases with GitHub credit protection: Windows and Android publish on Thursdays and Sundays @ 11:59 PM EST, while macOS and iOS (SideStore) publish once a week on Sundays @ 11:59 PM EST. A pre-flight commit check skips execution entirely when no new code has landed.
- Automatic beta version fallback in release workflow: scheduled builds with unbumped versions automatically calculate and publish the next patch beta pre-release (e.g. `v0.3.17-beta.1`) across Windows, Android, macOS, and iOS.

### Fixed (2)

- Reconnecting an account that needs attention now updates that account instead of adding a second one beside it. This was most visible with ChatGPT, whose sign-in sometimes reports an identity that differs from the one saved earlier.
- On mobile, the sidebar's minimum width counted its side padding twice, so it stopped resizing while there was still a wide gap between the sync text and the refresh button. It now resizes until the gap left of the refresh button matches the gap between the refresh and settings buttons.


## v0.3.16 - 2026-10-06 (8 changes)

### Improved (4)

- Usage bars above 30% on the sidebar and account cards are purple again.
- The sidebar + Account and + Group buttons are 32px tall.
- In the sidebar, + Group lines up with the right edge of the cards. Shrinking the sidebar stops at that row, with a little padding, and it can still be widened.
- Settings descriptions are shorter for appearance, launch at startup, account updates, the change log, and diagnostics.

### Security (4)

- Show QR Code now warns that a photo or screen recording of the animated frames can decrypt the accounts in that transfer.
- Wi-Fi pairing now asks you to compare all three groups of the verification code, and the connection is refused unless both devices confirm that full code. An older version of the app can no longer finish pairing.
- On a phone, an account whose saved sign-in could not be locked says so on that account. The app keeps trying to lock it, and the sign-in still works.
- Android sign-in only treats a reply as local when its host is exactly localhost or 127.0.0.1.


## v0.3.15 - 2026-10-06 (10 changes)

### Added (2)

- The empty dashboard now features one-click setup cards for popular providers (Anthropic Claude, Google Antigravity, OpenAI ChatGPT, and xAI Grok) with a quick fallback for custom or other providers.
- Settings is now organized into dedicated sections (Display, Updates, Devices) with Diagnostics, Paseo Bridge, and Keyboard Shortcuts tucked into a collapsible Advanced section.

### Changed (4)

- Add Account now lists Anthropic Claude first in the provider dropdown and defaults to Claude when opened without a preselected provider.
- Header "+ Account" and "+ Group" buttons are taller with larger icons and bolder text for easier clicking and tapping.
- Healthy usage bars and progress tracks now display green instead of purple, keeping purple focused on interactive chrome and badges.
- Dashboard summary cards now form a continuous strip, and the accounts metric is labeled "Healthy" instead of "Active".

### Improved (3)

- Screen readers now announce quota progress bars with their remaining percentage and label via accessible progressbar roles.
- The mobile account card action menu now supports full keyboard navigation (Escape to close with focus returned to the trigger, Arrow keys to navigate, Home/End).
- Transitions and animations are now disabled when your system prefers reduced motion.

### Fixed (1)

- The Action Needed summary card now displays a warning icon instead of a checkmark when accounts require attention.


## v0.3.14 - 2026-10-05 (10 changes)

### Improved (7)

- Wording is now consistent: the account menu says "Remove" (as on desktop), the collapse control says "Collapse", and "Show all" buttons use sentence case.
- The menu button now tells screen readers whether the navigation menu is open and which panel it controls.
- Account cards now show a small chevron on the provider icon so it is clear the icon expands and collapses the card. A collapsed card shows its lowest remaining percentage (colored by how low it is) beside the plan badge.
- The two percentages beside each sidebar group now have a tooltip ("Average left: 5-hour | 7-day"), and a missing 5-hour value shows "—" like the 7-day one instead of "NA".
- Secondary gray text (such as small labels in the sidebar footer and window pills) is a little brighter in Dark theme and darker in Light theme, so it is easier to read.
- On desktop, the account card header is less crowded: Move up and Move down are now in a "More actions" menu next to Refresh, Notifications and Remove, instead of two extra icons. Dragging and Alt+Arrow still reorder. The menu button now names the account for screen readers.
- The dashboard subtitle now describes the page you are on (all accounts, a provider, or a group) with its account count, instead of the same sentence everywhere.

### Fixed (3)

- Group save/delete and rename failures now show a readable message with the reason, instead of raw text such as "Error: …" or a generic "Unable to rename".
- Account Updates in Settings no longer shows "15 minutes" when the real interval is something else (for example after a device transfer from another version). Unusual intervals are now rounded to the closest option (such as 35 minutes to 30).
- The "Accounts / Active" card on the dashboard now counts only accounts that are live, instead of every account. Accounts that need attention are counted in the Action Needed card.


## v0.3.13 - 2026-10-05 (21 changes)

### Added (1)

- Light and dark themes. Choose Dark, Light, or System under "Appearance" in Settings; the choice applies immediately, is remembered, and also themes the window title bar and the Paseo Bridge window. Dark stays the default.

### Changed (6)

- Settings rows have less space above the titles and below the descriptions.
- In Settings, Auto-Start is now "Launch at Startup" with the description "Automatically start the app when your device starts.", Automatic Updates now has the description "Automatically check for new versions.", and Beta Releases is now "Include Beta Releases".
- Tapping Check Now in Settings no longer shows a separate "update available" notification, because the Settings page already shows the new version next to the button.
- In Light theme, the hamburger, account-name pen, account-card menu, Settings sidebar button, and account-card provider icon square use a white fill (icons and text black where they were already restyled). Those chrome buttons, plus Link Devices, Appearance, Account Updates, View, and Copy, use a darker purple outline so it reads on white. Opening the account-card menu or Account Updates dropdown uses a purple fill; closing them (second tap or choosing an item) returns the trigger to white. The pull-to-refresh chip is white in Light.
- In Light theme, purple-filled action buttons (Check Now, + Account, + Group, Connect to Device, Open ChatGPT Login, Open Claude Login, and the other primary buttons) now use white text. Dark theme keeps the original dark indigo on the light purple fill.
- The empty dashboard CTA is now "+ Account", matching the sidebar button.

### Fixed (14)

- On mobile, the hamburger, page title, and the sidebar's close button now sit vertically centered in their header, with an equal 10px of space above and below.
- The mobile status bar is now the same purple in Dark theme as in Light theme, so the clock and battery stay readable.
- Scroll bars now use the same purple as the mobile status bar in both themes.
- Sidebar and account-card usage bars, and the plan badge (Pro/$20, Free, ...), now use the same purple as the status bar and scroll bars. Amber and red low-usage bars are unchanged.
- In Light theme, the text inside plan badges (Pro/$20, Free, ...) is white, matching Dark theme, instead of black.
- The selected Settings button in the sidebar no longer has a thick left-edge bar; it uses the same uniform 1px purple outline and fill as the buttons on the Settings page.
- In Light theme on mobile, the status bar is now actually painted the same purple as Check Now. The earlier background strip sat behind the page, so the clock and battery were still hard to see.
- In Settings, the Automatic Updates toggle lines up with the title, matching Launch at Startup and Include Beta Releases, instead of sitting lower against the description.
- In Light theme on mobile, the Android status bar uses the same purple as Check Now so the clock, battery, and other system icons stay visible.
- Account-card error messages no longer touch the provider icon row above or the first usage-limit pill below; they have 10px of space on both sides.
- Account-card error messages are vertically centered between the provider icon and the first usage-limit pill, with equal spacing above and below.
- If an in-app update fails (for example because the APK is not signed with this app's certificate), the error now shows inside the App Update modal as well as on the Settings page.
- In Light theme, the Local Device Sync link code, code-entry field, and confirmation code are readable instead of white-on-white, and the Confirm step's Back button is the same red as the other pairing Back buttons.
- In Light theme, the mobile hamburger menu icon is readable instead of white-on-white.


## v0.3.12 - 2026-10-02 (24 changes)

### Added (1)

- Desktop keyboard shortcuts: Cmd/Ctrl+R refreshes all accounts, Cmd/Ctrl+N opens Add Account, Cmd/Ctrl+G opens Add Group, and Cmd/Ctrl+, opens Settings. They are listed under "Keyboard Shortcuts" in Settings (desktop layout only), and do nothing while a dialog is open.

### Improved (12)

- On mobile and touch devices, tapping the Settings button in the sidebar no longer shows a tooltip.
- Scroll bars are now a slightly more visible purple (#A078FF at 65% opacity, up from 45%), and the plan badge on account cards uses the same purple at 65% opacity.
- On account cards, the remaining percentage text now turns amber at 30% or less and red at 15% or less to match the progress bar.
- Unified the red accent color across the app: the Delete action in the account dropdown menu, and critical progress bars and percentages (<= 15%) now all use the signature red (`#c53131`).
- Updated the mobile hamburger menu button icon color to bright white to match the active state of the sidebar Settings button.
- In the sidebar, left-aligned the out-of-date accounts detail text with the sync status label above it instead of aligning to the status dot.
- Updated the sidebar Settings button, Settings action buttons (Link Devices, View, Copy), and the Account Updates dropdown to use crisp white for their inactive and active states.
- In the sidebar, increased the sync status text font size to 14px for better legibility.
- Tapping an Android update notification now opens the app directly to the "App Update" dialog showing release notes and the update action instead of the dashboard.
- Error banners now say what went wrong in plain words and what to do next (for example "Check your internet connection and try again") instead of showing technical text. The technical detail is added to the report from Copy Diagnostics, with email addresses and token-like text removed.
- Numbers now use equal-width digits throughout the app, so percentages, countdowns and counters no longer shift sideways as they change.
- Better screen reader and keyboard support: the Settings toggles are now announced as switches with their setting name (including Auto-Start, which had no name), every button has an explicit type, and the camera scanner area can be activated from the keyboard.

### Changed (9)

- The window limit labels on account cards (5h, 7d, 30d) now sit in a rounded pill with an orange, sky blue, or violet outline and tint, and the text inside is the same white as the percentage.
- The plan badge on account cards (Pro/$200, Free, and so on) now has a violet background with the same white text as the percentage.
- In the sidebar, shortened the sync status label from "Last synced all accounts" to "Synced all accounts".
- In the sidebar, resized the circular Settings button to 40×40px to match the pull-to-refresh circle size.
- In the sidebar, Settings is now a circular button placed on the right of the sync status bar, and inactive group cards and the settings button share a clean neutral black surface with purple selection styling.
- In Settings, updated the buttons (Link Devices, View, Copy) and the Account Updates dropdown to match the dark surface, purple border, and purple highlight styling.
- On desktop, the account card buttons now run in the same order as the mobile menu (Move up, Move down, Refresh, Notifications, Delete), and the Delete button is drawn quieter with extra space before it, turning solid red only on hover or keyboard focus.
- Usage bars and percentages now turn red at 15% remaining or less (previously 10%); the amber warning stage at 30% is unchanged.
- On mobile, the plan badge on account cards (Pro/$20, Free, and so on) is now 22px tall, the same height as the dropdown button beside it.

### Removed (1)

- In the sidebar, removed the Refresh All button from the sync status bar.

### Fixed (1)

- Progress bars and percentage numbers in the sidebar now properly turn amber at 30% or less and red at 15% or less to match the dashboard, instead of remaining purple.


## v0.3.11 - 2026-10-01 (25 changes)

### Added (3)

- In the sidebar, added an "+ Account" button beside the "+ Group" button to open the Add Account dialog directly from the sidebar.
- In the sidebar, added a circular purple "Refresh All" button beside the sync status line to trigger a refresh of all accounts.
- On mobile, added a Chrome-style pull-down-to-refresh gesture when the dashboard is at the top, displaying a floating circular refresh indicator that triggers "Refresh All" on a long pull.

### Improved (12)

- In account cards, balanced the vertical spacing around the progress bar and matched the gap above subsequent usage limit panes to the distance above the first limit pane.
- In Settings, capitalized all main words in section headings including "Start on Device Boot", "Include Beta Releases", "Enable Paseo Bridge", and "Integration Window".
- In Settings, updated the Diagnostics Copy button to use the primary purple button style matching Link Devices and Check Now.
- In the sidebar, repositioned the Settings button above the Refresh All and account sync status line.
- In the sidebar, styled the Settings button to match the primary purple look and feel of the "+ Account" and "+ Group" buttons.
- In the sidebar, updated the Refresh All button to match the dark elevated surface, purple border, and styling of the pull-to-refresh indicator.
- In the sidebar, repositioned the Refresh All button to the right of the sync status text in a balanced space-between toolbar layout and adjusted its tooltip alignment.
- In Settings, updated the Change Log and Integration Window "View" buttons to match the background, border color, and crisp white font color of the Account Updates dropdown menu.
- In the expanded mobile sidebar, styled the close button with a red background, red border, and crisp white X matching modal close buttons, and increased the size of the X across all modal close buttons.
- Matched the border color around the mobile header hamburger menu button to the exact color of its three icon lines.
- In the sidebar and model cards, removed the glow from the Refresh All button and matched the hamburger, card dropdown, and card edit pen buttons to its look and feel.
- In the dashboard summary cards, unified the stroke thickness, size, and styling of the Accounts, Action Needed, and Next Reset icons with an SVG alert icon and a brighter white color.

### Changed (9)

- Button labels now consistently use Title Case (for example "Open ChatGPT Login", "Select All", "Try Again", "Copy Diagnostics").
- Settings toggle labels now name the setting instead of giving an instruction: "Paseo Bridge", "Automatic Updates", "Beta Releases", and "Auto-Start on Device Boot" / "Auto-Start at Login".
- The usage bar on account cards now changes color with how much is left: purple normally, amber at 30% or less, and red at 10% or less.
- On mobile, the account card's "More actions" button is now the same size as the rename button, and the Settings toggles are slightly larger (48×24).
- Account cards now show each usage window's label on its divider line, with the progress bar below it and the remaining percentage (for example "57% left") and reset time under the bar.
- On mobile screens, reduced the bottom padding of account cards from 14px to 12px to match the card's horizontal padding.
- In the device pairing modal, the option to transfer settings and layout configuration is now checked by default.
- In Settings, simplified the Diagnostics description to note that bug reports have tokens, cookies, and emails removed.
- In the device pairing modal, shortened the settings toggle label to "Transfer settings & layout config:".

### Removed (1)

- Removed the redundant "Add Account" and "Refresh All" buttons from the main dashboard header and the mobile bottom actions footer.


## v0.3.10 - 2026-10-01 (53 changes)

### Added (1)

- Settings now has a Copy diagnostics button (also on the start-up error screen) that copies a report for bug reports: versions, settings, each account's status, and recent activity. Tokens, cookies, email addresses, and your user name are removed, and the app now keeps a small activity log to make problems easier to trace.

### Improved (16)

- On narrow screens the navigation menu now behaves like a proper dialog: Escape closes it, Tab stays inside it while it is open, focus returns to the menu button when it closes, and its buttons can no longer be reached while it is hidden.
- The Action Needed card is now announced with its count and a short instruction for screen readers, and its hint no longer says "Click", which did not fit touch screens.
- Dragging, reordering, and other layout changes no longer trigger extra background account lookups.
- Account card 5h/7d pills now include the model name for every provider, for example `7d limit · GPT`, `7d limit · Claude`, and `7d limit · Grok`.
- Settings now has an Include beta releases switch (off by default). When on, Check Now also offers beta pre-releases on Android, Mac, and Windows. On Mac and Windows a beta installs in the app like any other update.
- Refreshing a long list of accounts now happens a few at a time instead of all at once, which is gentler on your network and on the providers.
- Accounts that keep failing, or that a provider asks to slow down, are now retried less often (honoring the provider's requested wait) instead of on every update. Refresh and Refresh all still try immediately.
- Saving account updates is now lighter, especially on Windows, so the app stays responsive while many accounts refresh.
- Bucket group names are now limited to 80 characters, a group can hold at most 64 accounts, and you can have at most 64 groups, with a clear message when a limit is reached.
- The dashboard now shows when your data was last refreshed ("Last synced 5m ago"), says "Syncing…" while a refresh is running, and warns when some accounts have been left out of date.
- Countdowns and "Updated … ago" labels now update without redrawing the whole dashboard every second, so the app uses less CPU while it sits open.
- Tools that read the local API together (for example Paseo and a script) can now each make a short burst of requests without slowing each other down.
- A Claude usage bar that is untouched and has no reset time yet now says "Starts on first use" instead of "Rolling window".
- Copy diagnostics now lists each account's usage bars with their remaining percentage and whether a reset time was reported, to help explain cards without a countdown.
- The “Last synced all accounts” status now sits at the bottom of the sidebar, just above Settings, instead of under the dashboard title.
- Simplified the update toggles in Settings by renaming "App Updates" to "Automatically Update App" and removing the subtitle text under both update toggles.

### Changed (1)

- The update progress is now consistent: the release-notes dialog shows the download percentage like the settings page, the settings page no longer repeats "Downloading…" or "Verifying…" above the progress bar, and the red update button just says "Downloading…" while the percentage stays on the progress bar.

### Fixed (20)

- If a link cannot be opened (the change log or a link in the release notes), an error now appears instead of failing silently or only showing in a tooltip.
- If your settings cannot be reloaded after linking devices, an error now appears instead of showing stale settings.
- If the first refresh after adding an account fails, you are now told, rather than seeing the account with no data and no explanation.
- Claude accounts no longer stop updating after a temporary "access denied" response from Anthropic; the last known usage is kept and the account keeps refreshing.
- A locked or briefly unavailable system credential store, or a slow refresh, no longer leaves an account needing to sign in again after its sign-in was renewed.
- Changing how often accounts update no longer refreshes every account immediately; the new interval simply applies to the next refresh.
- Removing an account while it is being refreshed no longer leaves its saved sign-in behind in the system credential store.
- If the app cannot load its saved data when it starts, it now opens with an explanation and a Try again button instead of closing without any message.
- If the system credential store is locked or unavailable at startup, the app now still starts; only the local API stays off, and Settings shows why.
- An account you removed can no longer come back after linking devices when the removal and the transfer happen at the same time.
- Dragging the same account card a second time no longer makes it vanish. Before, the first drag of a card worked, but dropping that card again left it hidden until you switched to another view and back.
- On Android, tapping Update no longer leaves the button grayed out on "Downloading…" forever; the update now downloads and opens the Android installer, or shows what went wrong.
- On Android, encrypting saved sign-ins with the Android Keystore, update and usage alert notifications, and keeping device linking on Wi-Fi now work instead of failing because the app could not reach Android.
- The update button no longer gets stuck or re-enables itself mid-download when an automatic update check runs during a download.
- Dragging a tall account card (one with many model rows) no longer seems to make it vanish: the card is now dragged as a compact preview so the rest of the list stays in view, and dropping it between cards or in the gap above Next Reset puts it where your finger is instead of sending it back down the list.
- On Android, a card drag that Android interrupts (for example right after a long-press) no longer leaves the card hidden until you switch views. The drag now finishes by itself, or when you touch the screen again.
- On Android, updating from Settings now ends with Android's own "App updated" screen with Done and Open buttons, so you can reopen the app right away instead of finding it closed.
- The All page now follows the order you set by dragging sidebar groups, instead of keeping an older order from an earlier card drag.
- The dashboard now catches up right after you finish dragging a card, instead of waiting for the next automatic refresh.
- Connecting Google Cloud usage no longer tells you to sign in again when Google is only temporarily unavailable; it now says the refresh failed and why, and only asks you to sign in again when the authorization has really expired.

### Security (14)

- Linking devices now ignores unsafe account identifiers sent by the other device and assigns a local one, so a modified transfer cannot write outside the app's credential storage.
- The verification code shown when linking devices is now longer (three groups of four characters), which makes it much harder for someone on the same network to get both devices to show a matching code. When linking with an older version, the first two groups still match.
- Linking devices now limits the size of names, groups, and layout data received from the other device, so an oversized or malformed transfer cannot bloat your saved data.
- On Android, saved sign-ins are now encrypted with a key held in the Android Keystore instead of being stored as readable files. Existing sign-ins are upgraded automatically the first time the app starts.
- The Paseo bridge window can now only view bridge details and manage its token; it can no longer use the app's other actions.
- On Android, the app now shares only the downloaded update and camera photos with other apps, instead of its whole storage folders.
- On Windows, the app's private files are now locked to your account by its security identifier, using system tools from fixed locations, so a look-alike program or a changed user name can no longer weaken that protection.
- The app's page security rules are stricter, and the macOS app no longer requests USB or microphone access it never used.
- Account error messages no longer include raw connection details or text copied from a provider's reply; only short, plain messages are kept and shown.
- On Android, if a saved sign-in cannot be encrypted, the app now keeps retrying automatically and shows a warning until it succeeds.
- The local API now also slows down requests that present a wrong token, so a tool on your computer cannot keep guessing at the access token without being throttled.
- On Android, an update is no longer installed unless its published checksum is available and matches the download; a release without a checksum is rejected with a clear message instead of being installed unverified.
- An OpenCode sign-in cookie that contains line breaks or other invalid characters is now rejected instead of being sent to the provider.
- The Grok sign-in window now recognizes x.ai sign-in pages by their exact address, so a look-alike page cannot impersonate the sign-in step.

### Removed (1)

- Copy diagnostics no longer appends a drag gesture trace to the report.


## v0.3.9 - 2026-09-30 (19 changes)

### Improved (6)

- Account cards no longer show a Remaining Limit heading. The 5h/7d window pill sits on the left of the reset line, with the countdown and date together, for example `Resets in: 6d 6h (Oct 6 @ 2:34 AM)`.
- Antigravity reset rows now place the model group inside the window pill, for example `7d limit · Gemini` or `5h limit · Other`.
- Account cards now show the window and reset line above the percent bar, using `Reset:` and a compact time such as `2:34a`.
- Account card 5h/7d pills now say `5h limit` and `7d limit` instead of `window`.
- Accounts and sidebar groups can now be reordered without dragging: each account card has Move up and Move down buttons (in the More actions menu on small screens), and Alt+Up / Alt+Down moves the focused account card or sidebar group. Screen readers announce the new position.
- Reset times now follow your system's 12- or 24-hour setting, and dates follow your region's order. English 12-hour times keep the compact style, for example `2:34a`.

### Fixed (13)

- Claude account cards now show only the 5-hour and 7-day limits, and no longer add extra rows named after Anthropic’s internal quota codes such as Nimbus Quill.
- Claude account cards now show the signed-in email address instead of “Connected account.”
- Android now shows a status-bar notification when a newer GitHub release is available, and keeps trying until notifications are actually allowed instead of treating a silent drop as success.
- Tapping Update on Android downloads the GitHub APK first, then opens the system installer. If Android still needs permission to install apps, that screen opens and the installer continues when you return.
- Desktop development and tests no longer ask for the macOS Keychain password. Production desktop builds still store credentials in Keychain.
- Error messages now stay on screen until you dismiss them (or the failing action succeeds), appear at the top of the window, and say what failed, instead of vanishing after five seconds at the bottom of the page.
- Refreshing, renaming, or removing several accounts at once no longer clears another account's spinner or lets the same action start twice.
- Usage-limit alerts now show at most five at a time and are announced politely by screen readers instead of each one interrupting.
- The hidden "Loading accounts…" text no longer shows on desktop while the dashboard loads.
- If the first account refresh at start-up fails, an error now appears instead of nothing happening.
- Claude accounts on a paid plan (Pro, Max, Team) no longer show as Free. The plan is now re-read from Claude on every refresh, so upgrades and changes appear without reconnecting.
- Accounts now refresh on schedule again after the device sleeps or the app is in the background. On Android, returning to the app triggers a refresh if one is due. On Mac and Windows, a refresh that came due during sleep now runs within about 30 seconds of waking instead of waiting out a full interval.


## v0.3.8 - 2026-09-29 (6 changes)

### Fixed (4)

- Claude Google sign-in on Android no longer stops on a black screen after “You’re signing back in to Claude.” The Google popup now returns to the Claude login page so the account can finish connecting.
- Rearranging account cards on Android no longer leaves a card stuck overlapping the Next Reset summary, especially when dragging a card to the top of the list.
- Clicking Update in Settings no longer gets stuck on “Downloading…” when the update check or download stalls: the update fetch now times out and falls back to the releases download page, and a stalled download reports an error instead of spinning forever.
- After an Android in-app update downloads, the system installer now opens. The APK is saved in a folder Android is allowed to share with the package installer.

### Improved (2)

- Desktop releases now publish signed automatic-update artifacts, so clicking Update in Settings downloads and installs the new version in the app instead of opening the releases page. Note: installs from before this change still carry the old update key, so they need one manual download to pick up automatic updates.
- When a newer GitHub release is available, Android shows a system notification that an update is ready to download. Tapping it opens the app.

## v0.3.7 - 2026-09-18 (41 changes)

## v0.3.7 - 2026-09-18 (41 changes)

### Security (16)

- Android backups are disabled so account credentials are not copied to cloud or device-to-device backup.
- Android in-app updates now verify the APK’s signing certificate against this app, and the published SHA-256 checksum when GitHub includes one, before prompting to install.
- Account token refresh now loads, refreshes, and saves credentials under a per-account lock, and a timeout cannot discard a token the provider already rotated.
- Google AI Studio no longer puts API keys in request URLs, and network failures show a generic message instead of raw request errors.
- Android cleartext HTTP is limited to loopback (`localhost` / `127.0.0.1`); other HTTP is blocked.
- In-memory credential caches now enforce bounded lifetimes with automatic expiration, securely zeroizing secrets from memory when forgotten or evicted.
- Link Devices QR code SVGs are structurally validated and strictly sanitized with tag and attribute allowlists prior to DOM injection, preventing script injection.
- External links, OAuth authorization flows, and update release note links now strictly enforce HTTPS and trusted host allowlists, preventing opening untrusted URLs.
- Offline camera transfer decompression enforces a strict 16 MB output limit before memory allocation to prevent decompression bomb denial-of-service attacks.
- Provider response and parsing errors are sanitized to fixed status messages, preventing raw error fragments or sensitive response data from leaking into account error state.
- Removed unused auth file path configuration from Grok credentials to eliminate potential arbitrary file read primitives.
- Development certificate trust is strictly scoped to code signing on macOS and confined to debug overrides on Android, preventing development certificate exceptions from affecting production builds or acting as root authorities.
- Sign-in now shuts down the local callback server as soon as you cancel, time out, or finish, and does not reuse a one-time authorization code if a later status poll retries the connection.
- Loopback sign-in advertises the address the app actually bound, including IPv6 (`http://[::1]:port`), so the provider callback matches the listening socket.
- Google Antigravity account identity comes from Google’s signed-in userinfo response, not from unverified ID-token contents.
- Camera access is limited to this app (`camera=(self)`) instead of allowing any origin.

### Improved (12)

- Styled the Settings button in the sidebar to match the All Accounts and group cards with consistent white font coloring, a purple highlight border, inset left accent bar, and gradient background when active.
- Account name editing now cancels and preserves the original name when clicking outside the input or pressing Escape, saving changes only when confirming with the checkmark button or Enter key.
- Renamed the header title badge when viewing a custom bucket from "Custom Group" to "Group".
- The What’s Changed update sheet no longer includes a Full Change Log button, and its Update button matches the red Update control in Settings.
- The Device Transfer setting now describes syncing accounts and credentials securely across devices, without implying it only works over local Wi-Fi.
- Refined the Integration window setting description to "View local bridge status, auth tokens and connection URL."
- Aligned dashboard and settings spacing across mobile and desktop: standardized desktop bottom padding to 24px, fixed the desktop settings header title gap to exactly 18px, set desktop settings card gaps to 16px, aligned the mobile header top padding to match the sidebar drawer's top padding, balanced header and drawer bottom padding to 12px, set mobile footer action bar padding to 12px above and 8px below buttons (vertically aligning with the sidebar Settings button), and unified mobile settings card gaps and bottom padding to 10px.
- The Settings header now matches All Accounts: no subtitle, the same gray bar and bottom border, and the same gap down to the first card.
- Android in-app updates now show download progress from 0–100% in Settings and a system notification, then switch to installing when the package is ready.
- Moved the Paseo Bridge integration controls to a dedicated section on the Settings page beneath Change Log, making bridge status and settings accessible alongside app preferences.
- Removed the redundant Dashboard navigation item from the sidebar since the All accounts view provides the same dashboard overview.
- The Active Accounts summary card is now display-only, removing redundant click-to-reset behavior now that clicking the Action Needed card directly toggles between filtered accounts and all accounts.

### Fixed (13)

- Fixed mobile header jumping and changing height after opening modals on Android by removing hardcoded status bar fallback insets and relying on real system window insets.
- Fixed the mobile summary cards text wrapping unexpectedly onto multiple lines when the vertical scrollbar is visible.
- Fixed the mobile All Accounts layout shifting horizontally when the scrollbar appeared by resetting asymmetrical inner card padding and gutter reservations.
- The sidebar menu header now uses the same space under the menu button as the All Accounts header.
- The Settings header now keeps the same space under the menu button as All Accounts, so the title is no longer tight against the header’s bottom edge.
- Settings no longer leaves an empty footer bar on mobile. That bar is only for All Accounts actions such as Refresh All and Add Account.
- Tapping Update on Android no longer jumps straight to a stuck “Installing…” state. The app downloads first, reports errors if the installer cannot open, and asks you to allow unknown-app installs before downloading when that permission is missing.
- Removed the debug readout box that followed the mouse pointer and listed the element under the cursor.
- Clicking and holding an account card on the dashboard now keeps the grabbing cursor instead of snapping back to the default arrow. Trash, notification, refresh, and other card buttons still show the pointing hand.
- Restored the required client secret on Google OAuth token refresh and authorization code exchange, fixing the "google token refresh returned 400 bad request" error when refreshing Antigravity and Google AI Studio accounts.
- Fixed the sidebar hover cursor so hovering over the "All" accounts card shows the standard click pointer and every reorderable group card (including the card directly below "All") consistently shows the grab hand.
- Check for updates now supports full SemVer 2.0 prerelease precedence (including numeric token ordering like `-unrel.10` vs `-unrel.2`) and correctly treats prerelease installs like `0.3.6-unrel` as older than the matching release (`0.3.6`), so Android can offer the release APK instead of reporting that you are already on the latest version.
- Fixed the missing "Opens in a new window" hover tooltip and accessible description on the Integration window View button in Settings, matching the Change Log button.

## v0.3.6 - 2026-09-18 (133 changes)

### Security (4)

- Hardened Link Devices pairing against low-order key attacks: the Elliptic-curve Diffie-Hellman step now rejects non-contributory (low-order) peer public keys on both devices, preventing a malicious pairing link from forcing a predictable session key.
- Restricted Link Devices pairing links to local network addresses only (private, loopback, link-local, or Tailscale CGNAT IP literals); pairing links pointing at public internet hosts or DNS names are now refused instead of connecting.
- Link Devices sessions can no longer be crashed by another device on the local network sending garbage handshakes: rejected connections are throttled and the session keeps listening instead of shutting down after 5 failures. A device that connects but disconnects or misbehaves before picking a transfer direction no longer blocks the pairing; the sharing device returns to waiting so the intended device can still join.
- Hardened Link Devices peer-to-peer authentication by rejecting low-order (non-contributory) Diffie-Hellman public keys that could produce predictable shared secrets, and requiring pairing connection hosts to be local network IP addresses (private LAN, loopback, link-local, or Tailscale CGNAT) to prevent accidental connection or exfiltration over the public internet.

### Fixed (51)

- After scanning animated transfer codes, the verification code now appears instead of getting stuck on “Checking captured frames…”.
- Transferring accounts to a device again now restores accounts you deleted on that device, instead of skipping them.
- Link Devices transfers no longer remove accounts on the receiving device when those accounts were deleted on the sending device. Transfers only add or update.
- Tightened Link Devices spacing: halved the gaps around the air-gap “compare this code” line, and matched the space above and below the “Keep this screen visible” instruction on Show code.
- Choosing Receive in Link Devices no longer offers Show QR code in step 2, since that path exports this device’s accounts.
- The “Receive accounts on this device” label wraps instead of using an ellipsis.
- The Scan the code camera-switch button sits in the gap to the right of the viewfinder instead of overlapping it.
- Show code plus “No, use camera transfer” now always displays the animated QR codes, including after choosing Receive in step 1, instead of opening the camera viewfinder.
- Opening Link Devices no longer blanks the window after choosing Send or Receive first; a hook ran only while the modal was open and crashed the screen.
- Confirm & Import after an offline camera transfer now stays on Transfer Complete instead of flashing that screen and returning to the Transfer PIN prompt.
- Fixed account card header layout on mobile so the plan tier badge (e.g. Pro/$20) is positioned directly next to the actions drop-down toggle.
- In the Link Devices modal on mobile devices, kept the "Transfer accounts & credentials securely over Wi-Fi." subtitle on a single line across all views by normalizing the modal's horizontal padding during virtual keyboard mode, adjusting mobile subtitle sizing, and preventing awkward hyphen breaks in "Wi-Fi".
- Restored in-app browser sign-in for OpenCode Go on mobile, matching the Grok login flow, and prevented desktop OpenCode sign-in from opening an extra window in the system's default browser.
- Renaming a Grok/Cursor account to "Grok" now keeps that name on the dashboard instead of snapping back to Grok/Cursor.
- Sidebar provider rows now use the same name as the account cards, including after you rename an account.
- Sidebar provider rows now follow the same oldest-to-newest order as the dashboard cards when you add accounts.
- Link Devices Scan QR on macOS desktops (such as a Mac mini with a USB webcam) opens the attached camera in the viewfinder again, including during `tauri dev`, instead of showing an error after the system permission check.
- On mobile, dashboard account cards can now scroll fully above the Refresh All / Add Account bar, and expanding or collapsing the last card no longer briefly covers that bar.
- Desktop Scan QR in Link Devices now asks macOS for camera permission so the system prompt can appear, instead of failing immediately with a denied-camera error.
- Fixed Link Devices transfers merging multiple distinct accounts on the receiving device when the provider supplied a shared project id instead of unique account identities (most visible with several Antigravity accounts, where only one survived the transfer while the summary counted the merged ones as "updated"), and hardened account matching so accounts with different emails are never merged.
- Fixed Link Devices resurrecting accounts you had previously deleted: deletions now leave tombstones that travel with transfers, so the receiving device removes its copy and never re-adds the deleted account.
- Fixed Link Devices join codes timing out on Android ("No device found with that pairing code") when the phone was any side of a code-based connection, by acquiring the system multicast lock Android requires for mDNS traffic.
- Fixed Link Devices failing to connect on the phone while a VPN-based ad blocker (or any VPN/DNS filter) is active on Android: the app now tells Android to route pairing traffic over the Wi-Fi network directly for the duration of the pairing session, so LAN connections bypass the VPN tunnel and reach the other device.
- Fixed the "Current Version" label in Settings wrapping to two lines with longer prerelease version names (e.g. `0.3.6-unrel`) by reducing its font size and keeping it on a single line on mobile, and kept the "Check Now" button label on one line.
- Restored the app title above the navigation menu in the desktop sidebar, styled to match the size and color of the "All Accounts" label with spacing that mirrors the gap below the Integrations item.
- Fixed the Create / Edit Group modal remaining pinned to the top ceiling or stuck in compact sizing after the mobile virtual keyboard closes by decoupling keyboard styling from lingering text input focus and ensuring smooth animated transitions back to centered positioning and standard spacing.
- Fixed a flicker and gray "play button" media placeholder briefly appearing in the QR camera viewfinder when switching cameras on Android; the viewfinder now stays dark and smoothly fades in once the new camera stream is ready.
- Fixed the usage notification and remove account modals jumping to the top of the screen on mobile by removing overly broad keyboard ceiling pinning rules and eliminating false-positive keyboard detection when focusing checkboxes, buttons, or non-text controls.
- Fixed a regression where dropdown menus (such as provider selection, alert thresholds, and group filters) were clipped and could no longer display above or outside the modal when extended or opened upward.
- Fixed inconsistent header font sizes in Link Devices by ensuring the "Link Devices" title, kicker, and subtitle retain identical font styling between the 6-digit code entry view and all other Link Devices views.
- Fixed the modal close ("×") button automatically displaying its tooltip immediately upon opening a modal by excluding close buttons from initial programmatic auto-focus and restricting touch/focus tooltip triggers to visible user interaction.
- Fixed a pairing failure where a joining device silently ignored the host's rejection message and continued against a peer that had already aborted, producing confusing follow-up errors instead of a clear "host rejected the connection" message.
- Fixed the transfer-direction (send/receive) choice silently defaulting to "receive" when an unexpected value was sent; invalid choices are now rejected with an error on both devices.
- Fixed a race where rapidly starting or canceling Link Devices sessions could leave the sharing device showing a QR code for a session with no listener behind it; the interrupted start now reports an error asking you to retry.
- Fixed the modal "×" close button automatically displaying its tooltip upon opening a dialog by directing initial dialog focus to interactive content rather than the close control, restricting tooltip displays to genuine user interactions or keyboard navigation, and ignoring programmatic focus events on touch devices.
- Fixed regression where modal "×" close buttons and the Link Devices switch-camera button lost their absolute positioning due to universal tooltip styling rules, restoring the close button to the top-right corner of all modals and keeping the switch-camera button docked directly to the right of the QR viewfinder.
- Fixed sidebar window toggle evaluation: selecting 'H' (hourly / 5-hour) now strictly includes providers that actually have an hourly rate, correctly displaying a dash ('—') for Grok (7-day limit) and free ChatGPT (30-day limit), while selecting 'W' (weekly) displays the 30-day limit for free ChatGPT alongside 7-day and weekly provider limits.
- Fixed the 3-dot sidebar resize grip positioning at the bottom of the screen on mobile devices by enforcing absolute positioning and normalizing the resize handle layout to maintain vertical centering matching the desktop layout.
- Fixed saving alert thresholds for OpenAI / ChatGPT accounts on free plans by correctly recognizing the primary rate limit as a 30-day (`monthly`) window, ensuring fallback window duration detection, and permitting alert configuration saves even when cached usage data lacks duration metadata.
- Fixed account cards hiding metric labels for OpenAI / ChatGPT accounts, restoring the standard `[Model] · Remaining Limit` layout (`GPT · REMAINING LIMIT` on the left, `30d window` pill on the right) matching Antigravity and other provider cards.
- Fixed quota limit notifications (such as 5-hour and 7-day limits) not firing on Android and macOS: declared the missing `POST_NOTIFICATIONS` permission in `AndroidManifest.xml` and requested runtime authorization on Android 13+, configured a custom macOS notification center delegate so system alert banners are presented even when the application window is active and frontmost, expanded Antigravity quota evaluation to iterate through all model windows rather than stopping at the first window, broadened window ID matching to recognize `5h`, `5-hour`, `7d`, and `7-day` aliases, and added real-time in-app alert toasts so limit warnings are always immediately visible while using the application.
- Fixed accounts transferred via Link Devices causing repeated dashboard flickering and a continuously looping "Refreshing" state by ensuring pairing completion callbacks fire only once and memoizing the completion handler.
- Fixed account removal taking up to 10 seconds and keeping the confirmation modal open by making backend account deletion non-blocking on in-flight refresh requests, closing the removal modal immediately upon confirmation, and preventing in-flight network refreshes from resurrecting or writing data for deleted accounts.
- Fixed camera QR code scanning across Windows laptops, macOS desktops (such as Mac mini with USB webcams), and MacBooks by declaring macOS `NSCameraUsageDescription` and `Entitlements.plist` permissions, configuring device constraint adaptation (`facingMode: "user"` on laptops/desktops vs. `"environment"` on mobile), adding natural mirrored preview on front-facing webcams, serving dev through a secure `localhost` origin, adding graceful fallback constraints for external USB webcams and built-in cameras, and integrating cross-platform dual-inversion QR decoding via `jsQR` for platforms where native `BarcodeDetector` is unsupported in WebKit or Windows WebView2.
- Fixed buttons in Link Devices (such as "Back to My QR" and the "×" close button) requiring a double tap/click on touch screens and mobile WebViews by guarding CSS `:hover` states with pointer media queries, setting immediate touch-action manipulation, managing view focus transitions, and preventing DOM recreation conflicts.
- Fixed the top-right "×" modal close button being unresponsive in certain Link Devices views (camera scanner, manual code entry, and completed screen) by providing explicit modal close triggers and resolving close targets across all dialog sub-views.
- Fixed the Next Reset countdown on the dashboard intermittently flickering back and forth between "4h 59m" and "5h 0m" by ensuring current timestamps during render cycles, capping rolling-window countdowns to window boundaries, and omitting synthetic reset timers for accounts with unused quota.
- Fixed custom bucket groups and group-assigned provider accounts failing to transfer during device linking by properly mapping remote account IDs to local receiver IDs, upserting groups without duplicates, and automatically reloading the dashboard upon transfer completion.
- In desktop development mode, fixed accounts skipping export during device linking if their credentials were stored in macOS Keychain prior to private file storage.
- Fixed device linking failing when pairing with devices that have multiple network interfaces or VPNs (such as Tailscale) by directly discovering the local Wi-Fi subnet and prioritizing private LAN IPv4 addresses over VPN or loopback interfaces.
- Fixed scanning a device-link QR code with an external camera or QR scanner on Android opening the app without launching the pairing flow; the app now immediately opens Link Devices and connects as a client.
- Fixed Link Devices getting stuck on "Starting pairing session..." on Android caused by an uninitialized `ndk-context` panic when checking for pending pairing intents.
- Link Devices on Android now shows the join code, QR code, and copy-link row instead of hanging on local-network advertisement before the pairing screen can render.
- Choosing Send or Receive during device linking now continues to verification instead of appearing to do nothing after a short wait.
- The session fingerprint on mobile Link Devices is labeled Session, matching desktop.
- Reset countdowns under 24 hours now show hours and minutes (for example 1h 3m) instead of rounding up to the next whole hour.
- Dragging a dashboard card now keeps a grabbing-hand cursor everywhere — including over buttons, links, and empty space — until the card is dropped.
- The provider icon tooltip on dashboard cards now sits fully below the pointing-hand cursor so the label is not covered.

### Added (5)

- Added air-gapped animated QR code transfer to Link Devices, enabling direct account and settings synchronization between nearby devices that are not on the same Wi-Fi network (such as mobile cellular vs. laptop Wi-Fi or guest Wi-Fi client isolation) without third-party servers or hotspot configuration. The sender displays an animated looping sequence of encrypted QR frames alongside a 6-digit PIN, while the receiver automatically captures the frames via camera, verifies the PIN, and imports the credentials.
- Clicking the Action Needed summary card now filters the dashboard to only display accounts requiring attention, with a quick action to restore all accounts.

- Link Devices can now optionally transfer app settings and layout when sending accounts: enable "Also send settings & layout" on the verification screen to include App Updates and Start at Login toggles, account refresh interval, notification thresholds per account, backend card order, and sidebar layout (group order, provider order, 5h/weekly toggle, collapsed cards, and sidebar width). The receiver applies them automatically; older app versions ignore the extra data so transfers remain compatible.
- Added support for 30-day (`30d` / monthly) quota limits in the account notification modal and backend alert evaluation, allowing notifications to be configured for free ChatGPT / OpenAI accounts with monthly limit windows.
- Added secure, direct device-to-device credential transfer ("Link Devices") over local Wi-Fi, allowing you to synchronize your AI provider accounts and groups to another device without re-entering tokens or passwords. Pairing supports symmetric role selection ("Send accounts from this device" or "Receive accounts on this device") so either device can initiate. The sharing device shows a QR code and a 6-digit local-network join code; the joining device can scan the QR code or type the code. Security uses end-to-end authenticated encryption with visual fingerprint/SAS verification. The long pairing-link paste field has been removed.

### Improved (73)

- Show Link code, Show QR code, Enter Link code, and Scan QR code each use a distinct icon and badge color.
- The Link Devices step 2 screen uses the same title and subtitle after Send or Receive; Receive omits Show QR code (3 cards instead of 4).
- Link Devices copy: send/receive descriptions now say “another device”, the step 2 heading “How should this device connect?” is removed, and the Show QR continue line is a full underlined link: “After all frames are scanned, click here to continue.”
- Increased the space between “click here after scan complete” and the Back/Cancel buttons on the Show QR code screen.
- Tweaked the Link Devices settings-transfer note to use “alerts & card order”.
- Renamed the first Link Devices screen to “Send or receive accounts”, removed the chevrons from those role cards, and set the Enter Link code card description to “Type Link code shown on other device.”
- Link Devices step 2 now has separate Enter Link Code and Scan QR code cards, each opening the matching screen.
- Link Devices now starts with Send or Receive, then Show a code vs Scan or enter, then confirm the matching code. Only the device that shows a code hosts the session; the camera device can still scan. Choosing Show a code asks whether both devices are on the same Wi-Fi, then shows a static QR and link code or animated camera-transfer codes.
- The Link Devices step bar (Connect, Send or receive, Confirm) now draws connecting lines between the steps so progress from one to the next is visible.
- Aligned Link Devices Back actions: left on Scan / Enter code / Show this code, with Or Enter Code centered on Scan and Connect to Device on the right of Enter code, and a matching Back style next to Cancel on Show this code.
- Replaced the inline release notes section in Settings with a "View what changed in v<version>" link directly below the update available status indicator, opening a dedicated modal displaying formatted release notes with Markdown rendering.
- Account cards on the dashboard now display a pulsing red glowing dot centered with the plan badge (e.g. Go/$10) whenever an account requires attention or is disconnected, and the warning status badge now reads "ACTION NEEDED" instead of "ATTENTION".
- Renamed the primary connection buttons in the Add Account modal to "Open ChatGPT login", "Open Claude login", and "Open Antigravity login" (matching "Open Grok login" and "Open OpenCode login").
- Provider labels in the sidebar, cards, and related UI now use ChatGPT and Grok instead of GPT/Codex and Grok/Cursor.
- The Add Account name field now defaults to ChatGPT, Claude, Antigravity, AI Studio, Grok, and OpenCode Go, while the provider dropdown keeps its full names.
- Editing an account name now shows a red X and a green checkmark inside the field to cancel or confirm the new name.
- On mobile, the top header (hamburger menu and page title) now uses the same visible edge line as the bottom action bar, drawn along the header's bottom edge.
- Aligned the desktop dashboard "All accounts" title and subtitle with the API Integration header so they sit at the same vertical position.
- Matched the dashboard subtitle font size and style to the API Integration and Settings pages.
- Account card collapsed/expanded state and card order are now remembered separately on each dashboard page (All accounts, each provider, and each custom group), so collapsing Grok on All does not collapse it on the Grok page.
- Matched the desktop dashboard gap between the "All accounts" title and its subtitle to the API Integration page title-to-subtitle spacing.
- Moved the mobile sidebar's top content up to match the main pages, so the sidebar's close button horizontally aligns with the hamburger menu when the menu opens.
- The selected Dashboard and Integrations entries now use the exact same active highlight as the Settings footer entry: a full-height purple left edge inset into the button (replacing the previous shorter floating accent bar), along with the faded purple gradient and light border.
- Moved the mobile hamburger menu and page title closer to the status bar by reducing the top safe-area offset, tightening the previously large gap below the status bar on tall-cutout devices.
- The sidebar footer button now opens Settings instead of triggering an update check; update availability, manual checks, and installing updates remain available in Settings under App Updates.
- The app now always checks for a new version once at launch, even when the "Automatic updates" setting is turned off, so you are still informed about available updates; with the setting enabled, background checks now run every 8 hours instead of every hour.
- Enhanced all modal dialogs (including Account Alerts, Remove Account, Group Editor, and Usage details) to be fully vertically scrollable with touch-momentum scrolling and custom compact scrollbars when the on-screen mobile keyboard appears or when modal content exceeds the viewport height, ensuring all inputs, guidance text, and action buttons remain reachable.
- On mobile devices, the Create Group / Edit Group modal now pins against the top ceiling when the on-screen keyboard is displayed, maximizing vertical visibility so the group name input, account selection picker, and action buttons remain visible and operable above the keyboard.
- On mobile devices, the Add Account modal now positions with a 20px clearance directly above the on-screen keyboard when entering account names, API keys, or connection credentials instead of pinning against the top status bar, featuring responsive header compression, compact field spacing, and internal scrolling so fields and action buttons remain visible and easily reachable.

- Adjusted the tooltip offset for the "+ Group" button to sit 24px below the button, matching the provider icon tooltip distance to prevent the pointing-hand cursor from obscuring the tooltip text, and enabled full tooltip display for the "H" (5-hour) and "W" (weekly) average usage window toggle buttons with container overflow clearance and clean sidebar alignment.
- Positioned the 3-dot sidebar resize grip directly in the center between the sidebar card border and the sidebar edge, and broadened the purple hover accent line from 4.5px to 6.5px with an enhanced glow for a bolder, more responsive resizing indicator across desktop and mobile.
- Enhanced in-app notification toasts to display timestamps (e.g. `3:22 AM`), remain visible for 15 seconds, stack up to 5 concurrent alerts, and automatically reveal older queued alerts as alerts are dismissed.
- Configured active/foreground system notification delivery on macOS via a custom `UNUserNotificationCenterDelegate` implementation and on Android via a high-importance `NotificationChannel`, ensuring system banners and notification center entries are posted even when the app is active and focused.
- Optimized QR code scanning on mobile devices with multiple rear cameras by automatically prioritizing the primary wide camera sensor over auxiliary or ultra-wide lenses, applying continuous autofocus constraints with standard 1x zoom, supporting viewfinder tap-to-focus, and providing a camera switch option when multiple lenses are available.
- Enhanced camera enumeration and switching logic in Link Devices on multi-lens mobile devices (such as the Samsung Galaxy S26 Ultra with four rear cameras) to detect and cycle through all available rear cameras in logical focal order without skipping lenses, deduplicate auxiliary front-facing camera HAL entries to ensure the front camera only appears once per cycle, and redesigned the Switch Camera control into an obsidian purple circular button positioned directly to the right of and vertically centered with the camera viewfinder.
- On mobile devices, the Link Devices modal now positions with a comfortable 20px clearance directly above the on-screen keyboard during code entry rather than pinning to the top ceiling, and standardizes 24px vertical spacing between the subtitle, instructions, digits input box, Wi-Fi guidance note, security badge, and action buttons.
- Refined mobile safe-area spacing and status bar clearance, connecting native Android WindowInsets listeners to CSS variables and establishing a 60px minimum top offset so the hamburger menu and Dashboard title maintain ample breathing room below the status bar on devices with tall cutouts like the Google Pixel 7.
- Standardized all tooltips throughout the application to use the custom obsidian dark tooltip theme with prompt display timing and 3-second mobile auto-dismissal, including the purple circular Switch Camera button, modal close controls, sidebar toggles, and bucket header buttons, replacing OS-native delayed tooltips.
- The sidebar resize-handle tooltip now uses the same dark in-app tooltip as the account card trash, notification, and refresh buttons.
- Clickable controls now consistently use a pointing-hand cursor. The open-hand cursor is reserved for surfaces you can drag to reorder.
- The account card refresh button tooltip no longer repeats the last-updated time already shown on the card.
- Renamed device pairing action and modal title to "Link Devices" in Settings.
- Refined the Device Transfer setting description to "Sync accounts & credentials across devices securely over local Wi-Fi." and the Link Devices dialog subtitle to "Transfer accounts & credentials securely over Wi-Fi."
- Standardized modal header spacing and hierarchy across all dialogs (Link Devices, Edit Group, Account Alerts, and Add Account) so the vertical gap between the purple kicker and white heading is uniformly aligned.
- Redesigned the application icon to "Neural Orbit", featuring concentric telemetry quota rings and a central luminous AI spark on a modern dark squircle canvas across macOS, Windows, and Android.
- Enabled the grab hand cursor when hovering over account cards in the desktop dashboard, keeping pointer cursors on buttons and inputs.
- Fixed tooltips on action buttons (trash, notifications, refresh) being hidden behind adjacent cards when a card is collapsed; tooltips now always render above all other elements.
- Added a tooltip on the provider icon button in the dashboard showing "Click to expand card" or "Click to shrink card" to indicate the card can be collapsed or expanded.
- When quota reset countdowns are under 1 minute, the remaining time now steps down through 45s, 30s, 15s, and 5s instead of staying fixed at 1m.
- Configured application windows, Android launch themes, and the root document shell with a black background to eliminate the initial white flash during startup.
- In Link Devices, clicking "Confirm Transfer" during verification code confirmation now immediately shows a waiting spinner and status note ("Confirmed on this device. Waiting for the other device to confirm...") with the button disabled while waiting for the other device.
- In Link Devices, entering the 6-digit join code no longer auto-connects immediately upon typing the sixth digit, waiting until you click the "Connect to Device" button.
- Balanced the desktop sidebar "Check for Updates" button spacing so the gap below it matches the gap to its left and right.
- Redesigned the Link Devices dialog for maximum space efficiency and visual clarity by renaming "Join Code" to "Link Code" across the linking flow, adding clear instructions to enter the link code or scan the QR code from the other device, styling the "Back to My QR" button with a red background positioned consistently as the first button on the left across sub-views, removing the redundant "Copy Link" row, converting the code display into a clean static card without the unnecessary click-to-copy pill, combining session fingerprint and expiration countdown into a compact horizontal metadata row, balancing the Scan QR and Enter Code action buttons into a sleek two-button grid, optimizing QR code and camera scanner dimensions, and removing duplicate Cancel and Close buttons across all pairing steps.
- Positioned Device Transfer as its own dedicated section card in Settings, placed directly above the Start at login / device boot section.
- In the Link Devices code entry screen, styled the end-to-end encryption badge with a green shield icon, optimized horizontal spacing and font sizing so the security note fits on a single line without wrapping on mobile screens, flattened internal container nesting, reset conflicting inherited paragraph margins, and calibrated all vertical gaps between consecutive elements to a uniform 24px.
- On mobile and touch devices, tooltips (such as account card action buttons, provider icons, and sidebar resize grips) now automatically dismiss after 3 seconds so they do not remain permanently visible on screen after a tap.
- Desktop development builds now store credentials using private user-only file storage, eliminating macOS Keychain password prompts during `tauri dev`.
- Fixed custom bucket groups and group-assigned provider accounts failing to transfer during device linking by properly mapping remote account IDs to local receiver IDs, upserting groups without duplicates, and automatically reloading the dashboard upon transfer completion.
- In desktop development mode, fixed accounts skipping export during device linking if their credentials were stored in macOS Keychain prior to private file storage.
- Fixed device linking failing when pairing with devices that have multiple network interfaces or VPNs (such as Tailscale) by directly discovering the local Wi-Fi subnet and prioritizing private LAN IPv4 addresses over VPN or loopback interfaces.
- Fixed scanning a device-link QR code with an external camera or QR scanner on Android opening the app without launching the pairing flow; the app now immediately opens Link Devices and connects as a client.

- Fixed Link Devices getting stuck on "Starting pairing session..." on Android caused by an uninitialized `ndk-context` panic when checking for pending pairing intents.
- Link Devices on Android now shows the join code, QR code, and copy-link row instead of hanging on local-network advertisement before the pairing screen can render.
- Choosing Send or Receive during device linking now continues to verification instead of appearing to do nothing after a short wait.
- The session fingerprint on mobile Link Devices is labeled Session, matching desktop.
- Reset countdowns under 24 hours now show hours and minutes (for example 1h 3m) instead of rounding up to the next whole hour.
- Dragging a dashboard card now keeps a grabbing-hand cursor everywhere — including over buttons, links, and empty space — until the card is dropped.
- The provider icon tooltip on dashboard cards now sits fully below the pointing-hand cursor so the label is not covered.
- Camera transfers in Link Devices no longer ask you to type a 6-digit PIN: after the receiving device scans the animated codes, both devices show the same verification code, and you confirm the codes match before anything is imported — mirroring the Wi-Fi confirmation step.
- The Link Devices connection screen now offers three explicit choices — Show link code (same Wi-Fi), Show QR code (different networks), and Scan or Enter code — instead of asking a follow-up Wi-Fi question after tapping Show code.
 - Camera transfers in Link Devices now finish faster: larger QR frames cut a typical transfer from 23 animated frames to 16 with no change to the scanning process.
- Renamed the Link Devices card "Scan or enter code" to "Scan or Enter code".
- In the Link Devices “Show or scan a code” screen, the Enter Link code card now appears above Show QR code.
- Renamed the Link Devices step 2 screen from “Show or scan a code” to “How to connect devices”.

## v0.3.5 - 2026-09-03 (49 changes)

### Improved (30)

- On Android, tapping Update downloads the APK in the app and opens the system installer instead of sending you to GitHub in a browser.
- When an app update is available, the Settings action button now says Update instead of including the version number.
- On mobile, account cards use the same inset from the provider icon and action buttons to the card edges, and that spacing is shared by the rest of the card content.
- On mobile, the navigation sidebar can be resized by dragging its right edge, the same way it can on desktop.
- Desktop and mobile sidebars can be narrowed until just before the Group button would wrap under Accounts.
- On mobile, centered the sidebar 3-dots resize grip with balanced left and right spacing along the edge.
- The "You are on the latest version" update status toast in Settings now automatically dismisses after 5 seconds.
- Added mobile support for automatic startup on device boot with a native Android BootReceiver and unified settings storage.
- Standardized Account Updates dropdown options to 5, 10, 15, 30, 45, and 60 minutes, setting the default interval to 15 minutes.
- Permanently reserved scrollbar gutter space on the dashboard page so account cards do not horizontally shift when scrollbars appear.
- Refined descriptive copy across account removal, alert notifications, group creation, group deletion, and local API integration settings, and aligned the Integration window action button to a "View" button with icon matching Settings.
- Consolidated App Updates in Settings into a unified group card with a top-level automatic updates toggle and an embedded version status card with the Check Now action.
- Added a dedicated close button ("X") on the mobile sidebar positioned at the exact same screen coordinates as the collapsed hamburger menu button for seamless in-place toggling, alongside the purple "AI Usage Tracker" app title.
- Renamed the dashboard "Needs attention" metric card to "Action Needed".
- Reduced horizontal padding on account card status and plan badges (such as LIVE, GROK, and tier labels) for a more compact and balanced appearance.
- Refined the startup toggle descriptions in Settings to "Start app automatically at device startup." on mobile and "Start app automatically at login." on desktop.
- Shortened the App Updates setting description to "Automatically check for updates."
- Refined the Account Updates setting description to "Set how often the app updates your AI usage."
- Removed the excessive bottom spacing beneath account cards on mobile when scrolling to the bottom of the dashboard.
- Aligned the dashboard 5h window badge to the red tone of the card trash button and the 7d window badge to the yellow/amber tone of the notification button.
- Aligned the dashboard Next Reset summary time badge to the green color, border, and background tone of the card refresh button.
- Standardized spacing in the mobile sidebar with 18px gaps between the close button and Dashboard, 18px above and below the navigation divider, and a 36px bottom clearance beneath the update button.
- Redesigned the installed version display in Settings to show "Current Version: 0.3.5" on the first line, with the update status on the next line accompanied by a green status indicator dot when up to date, and a red status indicator dot with a red action button when an update is available. Checking for updates now overwrites "Up to date" and remains visible for a minimum of 0.5s.
- Renamed provider display names: "Codex/GPT" to "GPT/Codex", and "Grok" to "Grok/Cursor" across sidebar navigation, dashboard headers, account cards, modals, and backend defaults.
- Standardized gaps between account cards on mobile to 10px, matching the uniform spacing between the summary cards and the card list.
- Clicking a provider icon on an account card collapses the card down to its header and divider, hiding the metrics section. Clicking the icon again expands the card back out, with collapsed state remembered per account.
- Increased the vertical spacing between the account email and the card divider line on mobile for improved readability and balance.
- Enabled long-press card dragging across the entire account card (including the provider icon, header, and action buttons), while preserving quick click/tap actions for collapsing cards and header buttons.

### Fixed (21)

- Checking for app updates no longer reports that you’re up to date when GitHub hides the latest release (for example a private repository returning HTTP 404). Check Now now falls back to the GitHub Releases API so a newer tag such as 0.3.5 is detected even without `latest.json`.
- Removed the inner divider line along the bottom border of collapsed account cards while keeping header text position stationary.
- Eliminated text shifting and jumping when collapsing and expanding account cards by preserving exact header padding and divider line dimensions in both states.
- Standardized full vertical scrolling across all dialog boxes in the app (Provider Connection, Create/Edit Group, Group Delete Confirmation, Usage Notifications, Remove Account, and Google Cloud Quotas) so modal content and focused input fields remain fully accessible on small screens and when the virtual keyboard is open.
- Prevented dragged account cards from expanding wider than their original bounds or scaling up during reordering.
- Fixed the GPT icon scaling in the Create/Edit Group account picker modal by constraining provider images to the icon container bounds.
- Backing out of a provider sign-in page on Android no longer blocks adding an account with “Another provider login is already in progress.”
- On Android, tapping Continue with Google on Claude (and other provider sign-in pages) no longer hangs on a spinner. Google sign-in now opens in a real in-app window so it can finish.
- Claude sign-in now uses the same localhost callback Claude Code uses, so Anthropic does not reject the redirect the way OpenAI did for Codex/GPT.
- Signing in to Codex/GPT no longer fails on OpenAI’s generic Authentication Error page. The app now uses the same localhost callback OpenAI allows for Codex.
- Optically aligned the account card timestamp on the right side with the rounded top corner and boundary of the refresh button.
- Eliminated the highlight box flash when tapping the hamburger button on mobile by disabling default tap highlights and suppressing active/focus state flashing during sidebar slide-out.
- Returning to the app after the account-update interval has elapsed now refreshes accounts automatically, including when Android had paused the app in the background.
- Custom groups stay in the sidebar after every account is removed from them. Edit Group can now save with no accounts selected, and the empty group still has Edit and Delete.
- Account card remove, notification, and refresh buttons now sit on the same bottom edge as the provider icon.
- Desktop account cards now use 16px padding above and below the provider icon, with the updated-time label kept inside that header instead of sitting above the icon.
- On mobile, the account name and email are vertically centered with the provider icon instead of sitting above it.
- Fixed an issue where Settings update toasts remained visible indefinitely due to stale component memoization.
- Fixed an issue where toggling startup on mobile threw "plugin autostart not found"; startup behavior is now fully handled across desktop and mobile.
- Red error toasts now render in the page flow directly beneath the settings card in the exact same position as the update toast, and automatically dismiss after 5 seconds.
- Fixed horizontal card width jumping and size discrepancies on mobile between providers by dedicating `.provider-account-cards` as the sole scroll container and preserving invariant gutter room whether scrollbars are displayed or not.

## v0.3.4 - 2026-09-02 (40 changes)

### Improved (4)

- On mobile, placed the "Total accounts" and "Needs attention" summary cards side-by-side in the same row with "Next reset" spanning underneath.
- Made the mobile navigation sidebar narrower for a cleaner drawer layout.
- On mobile, tightened the spacing between the dashboard title and account count, and vertically centered both lines with the hamburger menu button.
- Balanced vertical spacing on mobile with equal padding above and below the header separator line.

### Fixed (21)

- Fixed baseline alignment in the sidebar so group titles and account counts are horizontally aligned with provider entries like Grok and Antigravity.
- Standardized header typography and vertical baseline alignment across all provider and custom group views.
- On mobile, the Custom Group badge now stays to the right of the group name instead of wrapping under the menu button.
- Checking for updates no longer reports that you’re up to date when the check actually failed (for example a network error or a missing package for this computer).
- The sidebar Check for Updates control is now a real button that stays in sync with Settings.
- Signing in to a provider no longer gets stuck or misses the result when the dashboard and the sign-in window both check login progress at the same time.
- Refreshing, renaming, or removing one account no longer freezes the action buttons on every other account card; only the affected card's controls are disabled.
- The “Next reset” summary now shows a larger plain countdown value (e.g. “45m”) instead of “… remaining”.
- Deleting an account group now opens a confirmation dialog (“Are you sure you want to delete this group?”) instead of deleting immediately, and account removal can no longer be triggered twice by rapid clicks.
- Dialogs (Add Account, Account Grouping, Usage Notifications, Google Cloud Usage, Remove Account) now trap keyboard focus, close with Escape unless a dropdown is open, restore focus to the button that opened them, and stop the background from scrolling while open.
- Restored the Settings Change Log row, which disappeared after the Settings title was removed.
- Clicking outside the Add Account dialog no longer cancels an in-progress provider sign-in; use Cancel to stop it deliberately.
- Accounts renamed to the same text as an old provider name (for example “OpenAI Codex”) keep the exact name the user typed; only accounts still carrying the original auto-generated legacy name display the modern provider name.
- Provider sign-in no longer stays on “Waiting for the browser callback…” if the app loses contact with the login. The dialog shows an error and a Retry button that resumes the same attempt.
- Reordering accounts in a mixed group now moves those cards only, instead of applying another provider’s order to them.
- AI Studio accounts added with only an API key now show KEY ONLY instead of CONNECTED, and the Cloud Usage connection opens immediately so quota setup is not skipped.
- Quota reset countdowns on account cards now show minutes when less than an hour remains (for example `8m` instead of `1h`).
- Empty custom groups stay in the sidebar after their last account is removed, with Edit and Delete on the empty dashboard.
- Paseo Bridge copy buttons now show a transient “Copied!” label and announce the result to screen readers.
- Provider and account dropdowns now expose listbox roles and active-descendant tracking so keyboard and screen reader navigation works.
- The global error banner and the empty loading state now use alert semantics, focus the Retry button, and show skeleton placeholders while accounts load.

### Added (2)

- The sidebar now has an All row as the default dashboard view, with provider and custom groups remaining as filters.
- Account cards now show when usage was last fetched, as relative time such as “Updated 2m ago”, above the remove, notification, and refresh buttons.

### Improved (13)

- The sidebar + Group button now uses the same purple background as Add Account.
- The Next reset pill now shows days and hours when more than a day remains (for example `1d 9h`).
- Renamed the sidebar navigation item from “Accounts” to “Dashboard.”
- Renamed the Settings heading from “Application Settings” to “App Settings.”

- The Settings update button is now labeled Check Now and stays compact on mobile, with a narrower Account Updates dropdown.
- Clarified the Automatic updates description: the app checks GitHub Releases for updates at startup and every hour.
- The Settings Change Log action is now a compact View button with a new-window icon, and the description reads “View full history of app changes.”
- The accounts page title now uses the same purple uppercase heading style as Settings and Integrations, including Accounts Dashboard when empty and the connected account/group name when accounts exist.
- Aligned the accounts page heading with the Settings and Integrations headings so they sit at the same height on desktop.
- Matched the accounts page “N accounts” subtitle to the Settings and Integrations description size and spacing.
- Settings now uses a single purple Application Settings heading instead of a separate Settings title.
- Integrations now uses a single purple API Integration heading instead of Local API plus Paseo Integration.
- Renamed the sidebar section from Usage accounts to Accounts, and kept the Group / H / W header visible on Android instead of clipping it off the narrow drawer.

## v0.3.3 - 2026-09-01 (15 changes)

### Improved (9)

- Reduced account card email subtitle font size and compacted header action padding on mobile screens so badges and action buttons fit cleanly within narrow viewports.
- Styled scrollbars across desktop and mobile with a custom Obsidian purple theme, adding a slim purple scrollbar along the right side of the account cards list on mobile when multiple cards overflow the screen.
- Replaced default OS select elements across all dialogs (Add Account provider picker, Google Cloud project selector, Bucket filters, Usage Alert thresholds, and Settings refresh intervals) with a custom theme-styled dropdown component featuring obsidian dark styling, smooth purple animations, multiline text wrapping for long provider descriptions on mobile, full keyboard navigation, and checkmark indicators, with Grok listed directly above Antigravity.
- Reorganized the mobile layout of the Usage Notifications dialog so window toggles and threshold labels stack vertically above their dropdowns with full width, preventing squishing on small screens.
- Enhanced modal containers and dropdown menus to float completely above dialog boundaries with elevated z-indexing and dynamic upward opening when near the bottom of the screen to prevent cutoff.
- Formatted Android release package names as `AI Usage Tracker_<version>.apk` to include the version number and match macOS and Windows release asset conventions.
- Replaced raw manifest error banners with a clean informational message ("You are on the latest version") when checking for updates and no newer release is found.
- Added mobile update checking for Android: queries GitHub for new releases, displays update notifications, and automatically opens the latest APK release page in the mobile browser when tapped.
- Updated Settings descriptions for Automatic updates, App updates, and Account updates, and resolved dropdown clipping in Settings by enabling visible card overflow.

### Fixed (6)

- Adding multiple Grok accounts now isolates the sign-in session in a clean, ephemeral profile so opening the sign-in window always displays a fresh login prompt instead of prematurely capturing an existing account, and distinct Grok accounts are now saved independently.
- Fixed Antigravity (Google) OAuth sign-in hanging on Android after selecting an email address by routing authentication through the in-app WebView interceptor, preventing OS background process freezing.
- Quota reset countdown badges now format as `Resets in: Xh` for windows under 24 hours and `Resets in: Xd Yh` (e.g. `1d 12h`, `6d 10h`) for windows over 24 hours, and are calculated directly in React across all models and windows.
- The mobile sidebar drawer now sits flush against the bottom of the status bar instead of leaving a gap below it.
- Replaced the Android launcher icon with the full-bleed purple design matching macOS and Windows, resolving the white background border and shrunken icon issue on Android devices.
- The mobile sidebar’s Check for Updates button now sits above the home indicator, with the same 12px gap below it as above Accounts.

## v0.3.2 - 2026-09-01 (20 changes)

### Security (8)

- Local account metadata, settings, and Android credential files are now created with owner-only permissions so they are never briefly readable by other users on the same machine.
- Grok connections now store and send only grok.com / accounts.x.ai session cookies. Existing saved Grok cookie bundles are trimmed on the next refresh, and a reconnect is required if no Grok session remains.
- Provider sign-in pages loaded inside the app are now restricted to each provider's own domains, so pop-ups and malicious links can no longer navigate the sign-in window to unrelated or script-based (javascript:, intent:) addresses.
- On Android, Google, Anthropic, and OpenAI sign-in now opens in the system browser instead of inside the app, so those sign-in pages can't reach the app's internal functions. In-app Grok sign-in on mobile still opens in the app so session cookies can be captured without pasting them. OpenCode Go on mobile still uses manual cookie entry.
- Switched Antigravity and Google AI Studio OAuth callback listeners to dynamic ephemeral loopback ports (`127.0.0.1:0`), eliminating loopback port contention and local pre-binding denial-of-service risks.
- Reduced Google AI Studio default connection scopes from broad administrative `cloud-platform` to least-privilege read-only monitoring and project inspection scopes, requesting service management only when Cloud Monitoring is explicitly enabled.
- OAuth sign-in success and error pages now send `no-store` caching and strict content security headers so those one-time callback pages are never cached or framed.
- The local bridge now verifies its bearer token with a standard constant-time comparison.

### Improved (5)

- Sidebar cards (both custom groups/buckets and provider summaries) and dashboard account cards can now be dragged or long-pressed on touch screens to swap and customize their order, preserving natural scrolling and syncing backend account ordering.
- Active card selection is preserved when dragging or swapping cards, preventing the displayed account view from unexpectedly switching.
- The Paseo Bridge token in the integration window is now hidden by default and can be revealed with a single click, keeping the masked value in the copied environment block as well.
- Updated the in-app Grok login window to open `https://accounts.x.ai/sign-in` directly.
- If accounts fail to load, the dashboard now shows the error and a Retry button instead of staying on “Loading accounts…”.

### Fixed (7)

- Fixed Open Grok login crashing the Android app immediately after tapping the button by keeping WebView cookie JNI methods through release minification.
- Fixed "Open Grok login" button crashing the Android app by guarding the desktop WebView window creation with a compile-time platform check; on Android the manual cookie-paste path is now shown automatically.
- Fixed Antigravity (Google), OpenAI, and Anthropic OAuth sign-in permanently hanging on Android; the loopback TCP callback server is desktop-only and cannot receive redirects from the Android system browser. These providers now show a clear message directing Android users to link accounts on the desktop app.
- Fixed `getCurrentWindow()` crash at startup on Android caused by missing window plugin metadata; the Paseo Bridge window check now falls back safely to `false` on mobile.
- Positioned the expanded mobile sidebar drawer flush directly below the mobile status bar with square corners, eliminating the top gap and preventing the drawer from covering status bar indicators.
- Expanded account usage progress bar tracks to span the full available width of the card, aligning flush with window badges and reset countdown timestamps.
- Styled the account rename pen button with a compact 22px badge and obsidian violet font, border, and background colors matching the visual style of the header action buttons.

## v0.3.1 - 2026-08-31 (20 changes)

### Improved (7)

- Standardized "5 hour", "Weekly", and rolling window metric labels to "Remaining Limit" across all provider account cards while preserving clean model categories for Antigravity (e.g. `Gemini · Remaining Limit`, `Claude & GPT · Remaining Limit`) and Claude.
- Styled `5h window` (Warm Amber), `7d window` (Obsidian Mint), and `Monthly` (Obsidian Lavender) duration badges with dark-mode theme colors for visual differentiation and contrast.
- Updated the in-app private Grok login window to open `https://accounts.x.ai/` directly for signing in.
- On mobile and small screens, account quota and usage metrics now render one per line with full-width progress bars for easier reading.
- Account card headers now display provider icons, account titles, status/plan badges, and action buttons in a single inline row across desktop and mobile screens, with status and plan badges neatly stacked and uniform 6px spacing between badges and action buttons across mobile and desktop screens.
- Renamed provider display names across sidebar navigation, dashboard headers, account cards, and modals: "OpenAI Codex" to "Codex/GPT", "Anthropic Claude" to "Claude", "Google Antigravity" to "Antigravity", "Google AI Studio" to "AI Studio", and "Grok / SuperGrok" to "Grok".
- Renamed "Check for App Updates" buttons to "Check for Updates" across the sidebar footer and Settings view.

### Fixed (13)

- Fixed installed version display in Settings to always show the active application build version (`v0.3.1`) regardless of remote update status.
- Enabled updater artifacts generation and updater manifest uploads in GitHub release automation.
- Fixed stale cached web views on Android after installing updated APKs by automatically invalidating and clearing the internal WebView cache upon version change.
- Fixed mobile touch scrolling flickering and jitter by ignoring touch events in card drag-and-drop reordering and enabling GPU compositing acceleration on dashboard cards.
- Configured light status bar text and icons (dark-theme system bar styling) on Android and refined mobile top spacing to eliminate status bar overlap and excessive gaps.
- Fixed duplicate account title rendering for Grok and added automatic email and user identity discovery from Grok session tokens and user profile endpoints.
- Fixed Grok and OpenCode in-app private login windows not closing automatically on Android by ensuring proper WebviewWindow closure and expanding multi-domain session polling across `accounts.x.ai` and `grok.com`.
- Resolved an Android initialization issue where invoking the desktop updater plugin or missing notification capabilities caused the mobile WebView to show a blank screen.
- Resolved Google / Antigravity OAuth login `Unregistered scope(s)` errors by standardizing the Cloud Code OAuth scope to `https://www.googleapis.com/auth/cloud-platform`.
- Fixed Android OAuth token exchange network failures caused by OS background connectivity restrictions by deferring and resuming token exchange when the app returns to the foreground.
- Fixed Android credential persistence and startup crash by using sandboxed private app storage permissions and early storage initialization.
- Fixed an Android crash when opening the Grok login window caused by a null pointer exception when reading empty webview cookie sessions.
- Added safe-area padding and a responsive slide-out mobile drawer navigation for Android and small touch screens.

## v0.3.0 - 2026-08-31 (54 changes)

### Added (4)

- Added support for building and sideloading on **Android**. Releases now provide an `.apk` package (`AI-Usage-Tracker.apk`) that can be installed directly onto Android phones.
- Added responsive **Mobile Navigation Drawer** with smooth slide-out transitions and safe-area padding for Android status bars and gesture bars.
- You can now create custom **Bucket Groups** to combine accounts (e.g. splitting multiple Antigravity or Grok accounts into separate work vs personal buckets). Each bucket shows as an independent row in the sidebar with its own usage calculations and filters the dashboard when selected.
- Settings now includes a toggle for automatic app updates. Manual update checks still work when the toggle is off.

### Improved (13)

- Sidebar provider and bucket rows now display the count of connected accounts in brackets next to their name (e.g. Antigravity (3), Grok (1)).
- The app now uses the name **AI Usage Tracker** in the installer, Dock, menu bar, window title, and GitHub releases.
- Account cards keep the rename control beside the account name, with Live/plan badges above the notification, remove, and refresh icons.
- Account notification, remove, and refresh controls are matched-size bordered buttons, colored amber, red, and green.
- Account cards, summary cards, settings cards, action buttons, and sidebar navigation controls use the app purple for their border on hover.
- Account-card actions are ordered remove, notifications, then refresh.
- Long account lists now scroll in the dashboard instead of compressing cards to fit the window.
- Background account quota refreshes now run concurrently rather than sequentially, reducing refresh latency when monitoring multiple accounts.
- Legacy account data migrations now execute once during application startup instead of running on every snapshot polling cycle.
- The Settings screen now retrieves the installed application version dynamically from the application runtime.
- The main window now reopens at its last size and position after Quit.
- The sidebar resize divider now features a 3-dot grip handle to indicate where the sidebar can be dragged to resize.
- Account passwords and the local API token are now stored in the Keychain as **AI Usage Tracker**. Existing **Paseo Usage Bridge** items are copied on first use.

### Security (27)

- Google authorization flows (Google AI Studio usage and legacy Antigravity) now use PKCE, so an intercepted authorization code cannot be exchanged without the verifier.
- The tracker no longer reads the Grok CLI's `~/.grok/auth.json`; Grok accounts rely solely on the browser session captured during guided sign-in. Reconnect a Grok account if its details were missing.
- OpenCode Go account emails are stored only in the backend account store; the app no longer writes them to browser storage and deletes the old entries on launch.
- Google Cloud project choices during AI Studio usage setup now use typed login-status fields instead of JSON embedded in the status message, and enabling Cloud Monitoring uses an explicit flag instead of a magic `enable:` prefix.
- Grok and OpenCode login windows now only navigate to `https://` pages; plain `http://` pages are blocked.
- The OpenCode manual-connection auth cookie field is now a masked password input.
- CI now audits frontend (`npm audit`) and Rust (`cargo audit`) dependencies for known vulnerabilities on every change.
- OpenAI and Anthropic login callbacks now use `127.0.0.1` instead of `localhost`, matching the loopback listener.
- Anthropic sign-in no longer requests API-key creation, Claude Code sessions, MCP servers, or file-upload access. Reconnect an Anthropic account to drop previously granted extra scopes.
- After credentials are copied into the current Keychain name, leftover **Paseo Usage Bridge** Keychain items are deleted.
- OpenAI account identity now comes from the authenticated userinfo and usage APIs instead of unverified JWT payload fields.
- OpenAI sign-in identifies this app instead of Codex CLI.
- The local health endpoint now requires the same bearer token as the usage endpoint.
- The local API allows at most one authenticated request per second. Extra requests return `429` with `Retry-After: 1`.
- Google Antigravity and Google AI Studio sign-in no longer request previously granted extra OAuth scopes.
- Google Antigravity sign-in no longer requests Cloud Platform write access, client logging, or experiment-config scopes. Reconnect an Antigravity account to drop previously granted extra scopes.
- Removing an account now fails if saved credentials cannot be deleted, so tokens are not left behind.
- Google AI Studio authorization now opens backend-defined least-privilege OAuth scopes directly without frontend scope escalation.
- Credential operations across all providers and login workflows now consistently use unified macOS Keychain single-item storage with automatic legacy chunk cleanup.
- Grok quota tracking now communicates exclusively via standard HTTPS API requests, eliminating external CLI subprocess execution and unsafe relative home directory fallbacks.
- OpenCode workspace identifiers are strictly validated to alphanumeric slugs, preventing path traversal and URL parameter injection.
- Local bridge API bearer token validation now hashes inputs with fixed-length digests before constant-time comparison to prevent timing side-channel length leaks.
- App settings, alert thresholds, and account ordering are written atomically via unique temporary files to prevent data corruption.
- The dashboard snapshot no longer includes the local API bearer token. The token is available only in the Integration details window.
- Grok account errors no longer show raw provider RPC text on the dashboard.
- Settings, alert, account-order, and account files are restricted to owner access. Existing world-readable copies are tightened on startup.
- Connecting or reconnecting an account no longer overwrites newer usage data and uses the same account lock as refresh.

### Fixed (10)

- OpenCode account connection now persists email addresses directly into backend storage and includes them in local API usage responses.
- The app no longer asks for Keychain access on every usage refresh. It asks when credentials are first unlocked or when they actually change.
- Account usage refresh now stops after 45 seconds if a provider does not finish responding.

- Login and callback pages no longer still refer to the former **Paseo Usage Bridge** name.
- Provider connection flows now atomically synchronize pending authentication state across all active setup stages, preventing concurrent connection attempts from colliding.
- Removing an account now synchronizes with background refresh tasks so in-flight refreshes cannot modify or resurrect deleted accounts.
- The remove-account control now opens a confirmation dialog and actually removes the account.
- The remove confirmation uses a red Remove button. Dialog close controls stay muted until hover, then use a red background and white X.
- Escape now closes add-account, notification, Google Cloud, and remove-account dialogs.
- Hovering account rename, remove, notification, and refresh controls now shows a tooltip.

## v0.2.47 - 2026-07-31 (4 changes)

### Fixed (2)

- Credits are no longer shown on Google Antigravity or OpenCode Go accounts, which do not report a credit balance.
- OpenAI usage-window badges now stay in the same top-row position used by other providers.

### Improved (2)

- Usage percentages now omit the redundant word **remaining**.
- Narrower account cards retain the exact same content, element positions, icon sizes, and typography; only flexible widths such as account names and usage bars contract.

## v0.2.46 - 2026-07-31 (3 changes)

### Fixed (1)

- OpenAI account cards now grow to fit all quota content instead of clipping shorter than their metrics.

### Improved (2)

- Provider-reported credits now appear inline with the percentage and usage bar instead of occupying a separate quota tile.
- Narrow account cards preserve the same information and visual structure while progressively tightening spacing, icons, and typography instead of switching to a different compact design.

## v0.2.45 - 2026-07-31 (3 changes)

### Improved (3)

- OpenCode Go's monthly quota now shows a **Monthly** usage-window badge alongside its percentage.
- Account-card notification, remove, and refresh controls move beside the email only when the title row would otherwise become crowded.
- Detailed account usage remains visible while the card can still contain its real text; compact percentages activate only after measured content overflow instead of at a fixed card width.

## v0.2.44 - 2026-07-30 (1 change)

### Improved (1)

- Detailed two-column account usage stays visible until an account card is genuinely narrow; compact mode now begins at 760px and the one-column fallback begins at 520px.

## v0.2.43 - 2026-07-30 (3 changes)

### Improved (2)

- Compact account cards now keep notification, remove, and refresh controls beside the account name and use the lower row for concise percentage and usage-window summaries based on each card's actual width.
- Provider and account dragging now follows the Trello-style interaction reference: the floating card tracks the pointer while a transparent full-size gap moves through the list and neighboring items animate into the exact pending order.

### Fixed (1)

- Accounts with multiple rows of usage limits no longer indent later rows with a misplaced vertical separator.

## v0.2.42 - 2026-07-30 (1 change)

### Fixed (1)

- Cancel and close controls now remain available while account authentication is waiting, immediately stop the active login attempt, and close private provider windows without waiting for a timeout.

## v0.2.41 - 2026-07-28 (1 change)

### Improved (1)

- Provider groups and account cards now move through the list while dragging, with a full-size destination preview showing the exact order before release.

## v0.2.40 - 2026-07-28 (3 changes)

### Added (1)

- Grok / SuperGrok accounts can now sign in through xAI's official Grok Build CLI and display provider-reported included-usage percentage and reset timing when xAI exposes that billing data.

### Fixed (2)

- Provider groups and account cards now use pointer-based reordering that works reliably in the desktop WebView and persists the resulting order.
- React now renders provider groups from the saved provider order instead of restoring the old fixed order after a drag.

## v0.2.39 - 2026-07-27 (7 changes)

### Fixed (7)

- Interrupted Google AI Studio OAuth setup can no longer leave the app stuck closing during startup refresh.
- Automatic account refreshes are isolated so one provider failure cannot take down the refresh controller or the desktop app.
- Google AI Studio accounts that have not completed Cloud setup, plus accounts already requiring reconnection, are skipped during automatic startup refresh.
- Provider credential read failures now suspend only the affected account and require reconnection instead of being retried as an application-wide startup failure.
- Opening Google AI Studio OAuth no longer triggers a self-repeating popup observer loop that can crash the app or leave it running invisibly in the system tray.
- Popup close buttons now update their disabled state without recursively retriggering the shared dialog observer.
- Invalid startup metadata is preserved in a quarantine file while the app recovers from `accounts.json.bak` or safe defaults instead of closing immediately after launch.

## v0.2.38 - 2026-07-27 (3 changes)

### Fixed (2)

- Google AI Studio Cloud setup no longer opens a Google 403 page caused by OAuth scopes that the current Google client does not accept.
- Every popup dialog now includes a visible top-right **X** close button.

### Improved (1)

- Google AI Studio setup now accurately explains that Google grants Cloud access while the app limits its own actions to project discovery, Cloud Monitoring usage, and an explicitly approved Monitoring enable action.

## v0.2.37 - 2026-07-27 (4 changes)

### Added (2)

- Google AI Studio usage setup now signs in with Google once, automatically identifies the Cloud project that owns the API key when Google permits it, and falls back to a project picker only when automatic discovery is unavailable.
- When Cloud Monitoring is disabled, setup now offers a separate **Enable Cloud Monitoring** approval instead of sending users through manual Google Cloud Console steps.

### Improved (2)

- Google AI Studio setup no longer asks users to find and paste a Cloud project ID.
- The initial Google authorization remains read-only; broader Cloud permission is requested only for the explicit one-time action of enabling Cloud Monitoring.

## v0.2.36 - 2026-07-27 (4 changes)

### Added (2)

- Google AI Studio accounts can connect the Google Cloud project that owns their API key with read-only Cloud Monitoring access and display provider-reported RPM, TPM, RPD, and TPD quota usage when Google publishes those metrics.
- Google AI Studio now appears as its own provider group instead of being mixed with Google Antigravity accounts.

### Improved (2)

- API-key-only Google AI Studio accounts now show **Connected** instead of **Live**, and project connections waiting for delayed Google metrics show **Waiting** instead of an unexplained unavailable value.
- Existing Google AI Studio testing accounts are migrated automatically without requiring the API key to be added again.

## v0.2.35 - 2026-07-27 (2 changes)

### Added (1)

- **Add Account** now includes a testing option for Google AI Studio API keys that validates the key, loads the model list directly from Google, and lets you choose which returned models to track.

### Improved (1)

- Google AI Studio testing accounts leave usage values unavailable when Google does not report them instead of estimating or calculating quota usage.

## v0.2.34 - 2026-07-26 (2 changes)

### Fixed (2)

- The global **Add Account** button now opens an unlocked provider-selection window so you can choose which account type to add.
- Reconnect actions still remain locked to the existing account’s provider.

## v0.2.33 - 2026-07-26 (4 changes)

### Added (2)

- Provider groups in the sidebar and account cards within each provider can once again be reordered by dragging, with the saved order restored after relaunch.
- Dragging near the top or bottom edge automatically scrolls long provider and account lists.

### Improved (2)

- The notification, trash, and refresh icons in account cards are now 50% larger while keeping transparent action buttons.
- Long provider and account lists now scroll independently within the available sidebar and dashboard space.

## v0.2.32 - 2026-07-26 (2 changes)

### Fixed (1)

- Replaced the clipped-looking refresh symbol with a complete circular two-arrow icon that renders cleanly at the account-card action size.

### Improved (1)

- Account usage metrics now show the reset date on the left and a right-aligned **Resets in: _Xh_** countdown calculated from the provider’s reset timestamp.

## v0.2.31 - 2026-07-26 (2 changes)

### Fixed (1)

- The bottom-left update control now displays **Check for App Updates** only once in every update state.

### Improved (1)

- Usage-window badges such as **7d window** now share the percentage row and are right-aligned within each account metric.

## v0.2.30 - 2026-07-26 (2 changes)

### Fixed (2)

- Restored the OpenAI quota details that were accidentally hidden in v0.2.29. OpenAI cards again show the remaining percentage, usage-window badge, purple usage bar, and reset time while omitting only the redundant **Session** heading.
- The sidebar update control now uses one real text label instead of displaying both its label and a generated duplicate.

## v0.2.29 - 2026-07-26 (11 changes)

### Added (1)

- OpenCode Go accounts now require an email address during setup so the connected email can be shown under the account name.

### Improved (10)

- OpenAI now uses a high-contrast white Blossom icon throughout the dark dashboard.
- All provider and account usage bars now use the dashboard’s purple accent color.
- Account plan badges now sit beside the account status badge.
- Account card actions are now unboxed and ordered as notifications, remove, and refresh, with a trash icon used for removal.
- Usage-window badges now sit directly above their usage bars and use white text and outlines.
- OpenAI account cards no longer show the Session metric or the provider-reported credit helper text.
- Google account cards no longer repeat Five Hour Limit or Weekly Limit in metric names and no longer show an empty credits metric.
- OpenCode Go account cards no longer show an empty credits metric.
- The sidebar update control now displays its label only once.
- The Account alerts label now has clearer spacing above the notification heading.

## v0.2.28 - 2026-07-26 (6 changes)

### Added (3)

- The account sidebar now groups accounts by provider and shows the provider’s average remaining 5-hour or weekly usage.
- **H** and **W** controls beside **Usage Accounts** switch the provider averages between the 5-hour and weekly limits.
- Each account card now has dedicated refresh, remove, and notification controls, plus inline account-name editing.

### Improved (3)

- The Accounts dashboard has been rebuilt to closely follow the new Obsidian utility mockup, including its colors, typography, navigation, summary cards, spacing, and account-card layout.
- Selecting a provider in the sidebar now displays all accounts connected to that provider in the main dashboard.
- Account notification settings now focus on the 5-hour and weekly limits.

## v0.2.27 - 2026-07-26 (4 changes)

### Added (2)

- Integrations now includes a toggle for enabling or disabling the Paseo Bridge.
- When the bridge is enabled, a **View** link opens a separate window with its status, endpoints, bearer token, environment configuration, token rotation control, and connection details.

### Improved (2)

- The Paseo Bridge is now disabled by default and no longer opens its localhost listener until explicitly enabled.
- Disabling the bridge now shuts down its local listener while preserving its configuration for later use.

## v0.2.26 - 2026-07-26 (2 changes)

### Improved (2)

- The sidebar update button now says **Update to v…** when a new version is available.
- The duplicate update banner and restart button in the main dashboard have been removed.

## v0.2.25 - 2026-07-26 (3 changes)

### Improved (3)

- Dashboard summary cards now use compact single-line layouts for connected accounts, accounts needing attention, and the next reset.
- The **Next Reset** card now shows only the countdown and account name.
- Accounts that need attention are now highlighted with a transparent red warning outline in the sidebar.

## v0.2.24 - 2026-07-26 (1 change)

### Added (1)

- Settings now includes a **View Change Log** button that opens the repository changelog.

## v0.2.23 - 2026-07-26 (4 changes)

### Added (2)

- Account update timing can now be selected from 5 to 60 minutes in 5-minute increments.
- A system notification now appears when a new app update is detected.

### Improved (2)

- The app now checks for updates every hour instead of every six hours.
- Settings now describes account refresh timing as **Account Updates** and focuses on the controls users need.

## v0.2.22 - 2026-07-26 (2 changes)

### Improved (2)

- The sidebar update button now says **Check for App Updates** and changes to a purple install button when a new version is available.
- A **View Change Log** link now appears below available updates and opens this repository changelog.
