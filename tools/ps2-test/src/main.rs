//! A small test for a real Windows PC: does PCSX2, started with the settings RX360 would write, show no window of its
//! own, wait while something is in front of it, and close without a question? It writes down what it sees.
//! Everything is kept in a folder beside this program. A PCSX2 that is installed is not touched.

mod read;

#[cfg(windows)]
mod watch;

/// One or two controllers, which is what the console has places for.
/// The settings for PCSX2 2.6.3. What is not in here has PCSX2's own value.
fn settings(bios: &str, code: Option<(&str, u8)>, players: usize) -> String {
    let mut s = format!(
        "[UI]\nSettingsVersion = 1\nSetupWizardIncomplete = false\nConfirmShutdown = false\nPauseOnFocusLoss = true\nStartFullscreen = true\n\
         HideMouseCursor = true\n\n[AutoUpdater]\nCheckAtStartup = false\n\n[Logging]\nEnableFileLogging = true\n\n[Filenames]\nBIOS = {bios}\n\n\
         [EmuCore]\nEnableFastBoot = true\nEnablePatches = true\nEnableGameFixes = true\nWarnAboutUnsafeSettings = false\n\n\
         [EmuCore/Speedhacks]\nEECycleRate = {}\n\n\
         [EmuCore/GS]\nupscale_multiplier = 3\nVsyncEnable = true\nOsdShowSpeed = true\nOsdShowFPS = true\nOsdshowPatches = true\n\n",
        code.map_or(0, |c| c.1)
    );
    if let Some((name, _)) = code {
        s += &format!("[Patches]\nEnable = {name}\n\n");
    }
    s += "[InputSources]\nKeyboard = true\nMouse = false\nSDL = false\nXInput = true\n\n[Hotkeys]\n\n";
    s += "[Pad]\nMultitapPort1 = false\nMultitapPort2 = false\n\n";
    const KEYS: [(&str, &str); 26] = [
        ("Up", "DPadUp"),
        ("Right", "DPadRight"),
        ("Down", "DPadDown"),
        ("Left", "DPadLeft"),
        ("Triangle", "Y"),
        ("Circle", "B"),
        ("Cross", "A"),
        ("Square", "X"),
        ("Select", "Back"),
        ("Start", "Start"),
        ("L1", "LeftShoulder"),
        ("L2", "+LeftTrigger"),
        ("R1", "RightShoulder"),
        ("R2", "+RightTrigger"),
        ("L3", "LeftStick"),
        ("R3", "RightStick"),
        ("LUp", "-LeftY"),
        ("LRight", "+LeftX"),
        ("LDown", "+LeftY"),
        ("LLeft", "-LeftX"),
        ("RUp", "-RightY"),
        ("RRight", "+RightX"),
        ("RDown", "+RightY"),
        ("RLeft", "-RightX"),
        ("LargeMotor", "LargeMotor"),
        ("SmallMotor", "SmallMotor"),
    ];
    for (port, pad) in [(1, 0), (2, 1)] {
        s += &format!("[Pad{port}]\n");
        if pad < players.max(1) {
            s += "Type = DualShock2\n";
            for (ps2, xbox) in KEYS {
                s += &format!("{ps2} = XInput-{pad}/{xbox}\n");
            }
        } else {
            s += "Type = None\n";
        }
        s += "\n";
    }
    s
}

#[cfg(windows)]
fn main() {
    watch::main();
}

#[cfg(not(windows))]
fn main() {
    print!("{}", settings("bios.bin", Some(("60 FPS", 1)), 1));
    eprintln!("This test is for Windows.");
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_ask_nothing_and_have_the_code() {
        let s = super::settings("b.bin", Some(("60 FPS", 2)), 1);
        for l in ["SettingsVersion = 1", "ConfirmShutdown = false", "BIOS = b.bin", "[Patches]\nEnable = 60 FPS", "EECycleRate = 2", "Cross = XInput-0/A"] {
            assert!(s.contains(l), "{l}");
        }
        assert!(!super::settings("b.bin", None, 1).contains("[Patches]"));
    }
}
