# UAT: Install (Windows)

Tests of the Windows installer. Part of the [user acceptance tests](UAT). You need a Windows 10 or 11 computer and the file `fluutcam-<version>-windows-x86_64.msi` of the build you are testing. See [Install](Install). Write the graphics device (Settings, System, Display, Advanced display) on the record sheet: a computer with Intel graphics is the most useful one for UAT-WIN-02.

---

### UAT-WIN-01 Install the MSI

- **Steps:**
  1. Double-click the `.msi`. If SmartScreen warns about an unsigned build, choose **More info** and **Run anyway**, and write that on the record sheet.
  2. On the welcome page, click **Install**.
  3. Wait for the finish page. Leave the box **Start FluutCAM** ticked and click **Finish**.
  4. Close FluutCAM. Open the Start menu and search for FluutCAM.
- **Expected:** No administrator prompt. The installer shows a welcome page with **Install** and **Cancel**, and no licence page and no folder page. A progress bar shows while it installs. The finish page says the setup is complete and has the box **Start FluutCAM**, ticked. **Finish** closes the installer and the FluutCAM window opens. FluutCAM is in the Start menu with its icon. The folder `%LOCALAPPDATA%\Programs\FluutCAM` holds `fluutcam.exe`, `fluut.exe` and the two licence files.
- [ ] Pass

### UAT-WIN-02 Start it from the Start menu

- **Preconditions:** UAT-WIN-01.
- **Steps:**
  1. Start FluutCAM from the Start menu.
  2. Open **About FluutCAM** and note the version.
  3. Close FluutCAM.
- **Expected:** Only the FluutCAM window opens: no console window, before or beside it. The window stays open and the viewport draws. The version is the one you installed. If the window does not open, write the graphics device and driver version on the record sheet and see [Troubleshooting](Troubleshooting).
- [ ] Pass

### UAT-WIN-03 The theme with either Windows mode

- **Preconditions:** UAT-WIN-01.
- **Steps:**
  1. In Windows Settings, Personalization, Colors, set **Choose your mode** to **Light**.
  2. Start FluutCAM. Look at the ribbon, the panels, the status bar and the viewport.
  3. Click **Light theme**, look again, then click **Dark theme**.
  4. Close FluutCAM, set the Windows mode to **Dark**, and repeat steps 2 and 3.
- **Expected:** With either Windows mode, FluutCAM starts dark everywhere: no part of the window is light. **Light theme** makes all of it light, and **Dark theme** all of it dark again.
- [ ] Pass

### UAT-WIN-04 Uninstall

- **Preconditions:** UAT-WIN-01, with FluutCAM closed.
- **Steps:**
  1. Open Settings, Apps, Installed apps, find FluutCAM and click **Uninstall**.
  2. Look in the Start menu and in `%LOCALAPPDATA%\Programs`.
  3. Look for the folder `%LOCALAPPDATA%\FluutCAM`.
- **Expected:** The uninstall ends without an error. FluutCAM is gone from the Start menu and its folder from `%LOCALAPPDATA%\Programs`. The folder in step 3, with your settings and crash reports, is still there if FluutCAM made it.
- [ ] Pass

### UAT-WIN-05 The log file

- **Preconditions:** UAT-WIN-02.
- **Steps:**
  1. Start FluutCAM from the Start menu, wait until the window is open, and close it.
  2. Open the folder `%LOCALAPPDATA%\FluutCAM\logs` in File Explorer.
  3. Open `fluutcam.log` in Notepad.
  4. Start and close FluutCAM again, and look in the folder again.
- **Expected:** After step 1 the folder holds `fluutcam.log`. Its first line names FluutCAM, the version you installed (as in **About FluutCAM**) and `windows`. A later line names the graphics adapter, its backend (`Dx12` or `Gl`) and its driver; write them on the record sheet. After step 4 the folder holds `fluutcam.log` and `fluutcam.1.log`, and no other log files.
- [ ] Pass
