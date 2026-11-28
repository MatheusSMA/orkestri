use ork_setup::{Screen, Ui, t};
use std::{env, error::Error, fs, io::Write, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};
use windows_sys::Win32::{Foundation::*, System::Registry::*, UI::WindowsAndMessaging::*};

include!(concat!(env!("OUT_DIR"), "/payload.rs"));

const VERSION: &str = env!("ORK_VERSION");
/// desktop_host.rs APP_ID: pinned shortcuts and toasts group with the app's windows.
const APP_ID: &str = "br.matheus.orkestri.next";
/// Microsoft's Evergreen bootstrapper of the WebView2 runtime (the portals need it).
const WEBVIEW2: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
const GO: i32 = 100;

type Res<T = ()> = Result<T, Box<dyn Error>>;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Setup {
    root: PathBuf,
    name: &'static str,
    test: bool,
}

impl Setup {
    fn app(&self) -> PathBuf {
        self.root.join("orkestri-next")
    }
    fn uninstaller(&self) -> PathBuf {
        self.root.join("uninstall.exe")
    }
    fn key(&self) -> Vec<u16> {
        wide(&format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", self.name))
    }
    fn shortcuts(&self) -> Res<Vec<PathBuf>> {
        let file = format!("{}.lnk", self.name);
        if self.test {
            let dir = self.root.join("shortcuts");
            return Ok(vec![dir.join("Start Menu").join(&file), dir.join("Desktop").join(&file)]);
        }
        use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
        [FOLDERID_Programs, FOLDERID_Desktop].iter().map(|id| unsafe {
            let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
            let dir = PathBuf::from(path.to_string()?);
            windows::Win32::System::Com::CoTaskMemFree(Some(path.0 as _));
            Ok(dir.join(&file))
        }).collect()
    }
}

fn same(a: &Path, b: &Path) -> bool {
    a.display().to_string().eq_ignore_ascii_case(&b.display().to_string())
}

/// Whether a process runs from the app folder (Orkestri.exe or its `orkestri` command).
fn running(app: &Path) -> bool {
    use windows_sys::Win32::System::{Diagnostics::ToolHelp::*, Threading::*};
    let prefix = format!("{}\\", app.display()).to_lowercase();
    let mut found = false;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more && !found {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
            if !process.is_null() {
                let (mut path, mut len) = ([0u16; 1024], 1024);
                if QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0 {
                    found = String::from_utf16_lossy(&path[..len as usize]).to_lowercase().starts_with(&prefix);
                }
                CloseHandle(process);
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    found
}

/// Whether the WebView2 runtime is installed (per machine or per user), as Microsoft's distribution guide checks it.
fn webview2() -> bool {
    const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    [(HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\WOW6432Node\{CLIENT}")), (HKEY_CURRENT_USER, format!(r"Software\{CLIENT}"))].into_iter().any(|(hive, key)| {
        let (mut value, mut len) = ([0u16; 64], 128u32);
        let read = unsafe { RegGetValueW(hive, wide(&key).as_ptr(), wide("pv").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), value.as_mut_ptr() as _, &mut len) };
        read == 0 && !matches!(String::from_utf16_lossy(&value[..(len as usize / 2).saturating_sub(1)]).as_str(), "" | "0.0.0.0")
    })
}

/// A shortcut to the app under Orkestri's AppUserModelID.
fn shortcut(lnk: &Path, exe: &Path) -> windows::core::Result<()> {
    use windows::Win32::{Foundation::PROPERTYKEY, System::Com::{StructuredStorage::*, *}, System::Variant::VT_LPWSTR};
    use windows::Win32::UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, SHStrDupW, ShellLink};
    use windows::core::{GUID, HSTRING, Interface};
    // PKEY_AppUserModel_ID of propkey.h.
    const AUMID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe))?;
        link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap()))?;
        link.SetIconLocation(&HSTRING::from(exe), 0)?;
        let id = PROPVARIANT { Anonymous: PROPVARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
            vt: VT_LPWSTR,
            Anonymous: PROPVARIANT_0_0_0 { pwszVal: SHStrDupW(&HSTRING::from(APP_ID))? }, // freed by PROPVARIANT's drop
            ..Default::default()
        }) } };
        let store: IPropertyStore = link.cast()?;
        store.SetValue(&AUMID, &id)?;
        store.Commit()?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk), true)
    }
}

/// A folder rename that waits out the short locks of a just-ended app or of an antivirus scanning new files (os error 5).
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    fs::rename(from, to)
}

fn registry(code: WIN32_ERROR) -> Res {
    if code == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(code as i32).into()) }
}

/// What the copy of the files is of the whole install on the bar: 90% (the folder swap, the shortcuts and the entry
/// are the rest).
fn copied(done: usize, total: usize) -> f32 {
    0.9 * done as f32 / total.max(1) as f32
}

/// Writes the app folder (an upgrade swaps only it: `profiles` beside it is never touched), uninstall.exe, the shortcuts
/// and the uninstall entry. `step` hears how far it is (0 to 1) and what it does.
fn install(s: &Setup, step: &mut dyn FnMut(f32, &str)) -> Res {
    if FILES.is_empty() {
        Err("this setup was built without the app (tools/pack.ps1 embeds it)")?
    }
    let (app, new, old) = (s.app(), s.root.join("orkestri-next.setup"), s.root.join("orkestri-next.old"));
    for dir in [&new, &old] {
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
    }
    let (total, mut done) = (FILES.iter().map(|f| f.1.len()).sum::<usize>(), 0);
    for (name, bytes) in FILES {
        let path = new.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        let mut file = fs::File::create(path)?;
        for chunk in bytes.chunks(1 << 20) {
            file.write_all(chunk)?;
            done += chunk.len();
            step(copied(done, total), t("Copiando os arquivos…", "Copying the files…"));
        }
    }
    step(0.92, t("Colocando o app no lugar…", "Putting the app in place…"));
    if app.exists() {
        rename(&app, &old)?;
    }
    if let Err(e) = rename(&new, &app) {
        fs::rename(&old, &app).ok();
        Err(e)?
    }
    fs::remove_dir_all(&old).ok();
    let me = env::current_exe()?;
    if !same(&me, &s.uninstaller()) {
        fs::copy(&me, s.uninstaller())?;
    }

    step(0.95, t("Criando os atalhos…", "Making the shortcuts…"));
    let exe = app.join("Orkestri.exe");
    unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED).ok()? };
    for lnk in s.shortcuts()? {
        fs::create_dir_all(lnk.parent().unwrap())?;
        shortcut(&lnk, &exe)?;
    }

    step(0.98, t("Registrando em Aplicativos instalados…", "Adding it to Installed apps…"));
    let mut uninstall = format!("\"{}\"", s.uninstaller().display());
    if s.test {
        uninstall += &format!(" --root \"{}\"", s.root.display());
    }
    let key = s.key();
    let text = [
        ("DisplayName", s.name.to_owned()),
        ("DisplayIcon", format!("{},0", exe.display())),
        ("DisplayVersion", VERSION.to_owned()),
        ("Publisher", "Matheus".to_owned()),
        ("InstallLocation", s.root.display().to_string()),
        ("QuietUninstallString", format!("{uninstall} /S")),
        ("UninstallString", uninstall),
    ];
    for (name, value) in text {
        let value = wide(&value);
        registry(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), wide(name).as_ptr(), REG_SZ, value.as_ptr() as _, value.len() as u32 * 2) })?;
    }
    let size = (total / 1024) as u32; // KB
    for (name, value) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        registry(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), wide(name).as_ptr(), REG_DWORD, &value as *const u32 as _, 4) })?;
    }
    step(1.0, t("Pronto", "Done"));
    Ok(())
}

/// Removes the app folder (with the updater's orkestri-next.* siblings), the shortcuts, the uninstall entry and, when asked,
/// the data. uninstall.exe and the root go at the end of the run (`forget`).
fn uninstall(s: &Setup, data: bool, step: &mut dyn FnMut(f32, &str)) -> Res {
    step(0.1, t("Removendo o app…", "Removing the app…"));
    for entry in fs::read_dir(&s.root)? {
        let path = entry?.path();
        if path.file_name().unwrap().to_string_lossy().starts_with("orkestri-next") {
            fs::remove_dir_all(&path)?;
        }
    }
    step(0.6, t("Removendo os atalhos…", "Removing the shortcuts…"));
    for lnk in s.shortcuts()? {
        fs::remove_file(lnk).ok();
    }
    if s.test {
        fs::remove_dir_all(s.root.join("shortcuts")).ok();
    }
    step(0.75, t("Removendo a entrada em Aplicativos instalados…", "Removing it from Installed apps…"));
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, s.key().as_ptr()) };
    let profiles = s.root.join("profiles");
    if data && profiles.exists() {
        step(0.85, t("Apagando os seus dados…", "Deleting your data…"));
        fs::remove_dir_all(profiles)?;
    }
    step(1.0, t("Pronto", "Done"));
    Ok(())
}

/// The end of an uninstall: uninstall.exe and the root once empty.
fn forget(s: &Setup) -> Res {
    if same(&env::current_exe()?, &s.uninstaller()) {
        // A running exe cannot delete itself: cmd does it once this process has ended.
        Command::new("cmd")
            .raw_arg(format!("/c ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\" 2>nul", s.uninstaller().display(), s.root.display()))
            .current_dir(env::temp_dir())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn()?;
    } else {
        fs::remove_file(s.uninstaller()).ok();
        fs::remove_dir(&s.root).ok();
    }
    Ok(())
}

fn buttons(list: &[(i32, &str)]) -> Vec<(i32, String)> {
    list.iter().map(|(id, label)| (*id, label.to_string())).collect()
}

/// Waits while Orkestri runs from the app folder, asking to close it (silent: no question). False: it still runs.
fn closed(s: &Setup, ui: Option<&Ui>) -> bool {
    while running(&s.app()) {
        let Some(ui) = ui else {
            eprintln!("Orkestri is running from {}: close it first", s.app().display());
            return false;
        };
        let ask = Screen {
            title: t("O Orkestri está aberto", "Orkestri is running").into(),
            text: t("Feche o Orkestri (também pela bandeja) e tente de novo.", "Close Orkestri (also from the tray) and try again.").into(),
            buttons: buttons(&[(IDRETRY, t("Tentar de novo", "Try again")), (IDCANCEL, t("Cancelar", "Cancel"))]),
            ..Default::default()
        };
        if ui.ask(ask).0 != IDRETRY {
            return false;
        }
    }
    true
}

/// A failure: its message and a retry (silent: the message on stderr). True: try again.
fn retry(ui: Option<&Ui>, error: &str) -> bool {
    let Some(ui) = ui else {
        eprintln!("{error}");
        return false;
    };
    let ask = Screen {
        title: t("Não deu certo", "Something went wrong").into(),
        text: error.into(),
        buttons: buttons(&[(IDRETRY, t("Tentar de novo", "Try again")), (IDCANCEL, t("Fechar", "Close"))]),
        ..Default::default()
    };
    ui.ask(ask).0 == IDRETRY
}

/// Runs `work` behind the bar of a screen titled `title` (silent: no screen), with a retry on each failure. False: it
/// failed and the person gave up.
fn working(ui: Option<&Ui>, title: String, mut work: impl FnMut(&mut dyn FnMut(f32, &str)) -> Res) -> bool {
    loop {
        if let Some(ui) = ui {
            ui.show(Screen { title: title.clone(), progress: Some(0.0), ..Default::default() });
        }
        match work(&mut |at, step| if let Some(ui) = ui { ui.progress(at, step) }) {
            Ok(()) => {
                if ui.is_some() {
                    std::thread::sleep(std::time::Duration::from_millis(400)); // the full bar, seen for a moment
                }
                return true;
            }
            Err(e) => if !retry(ui, &e.to_string()) {
                return false;
            },
        }
    }
}

/// The root of the install this one replaces (its uninstall entry), if its app folder is still there.
fn installed(s: &Setup) -> Option<PathBuf> {
    let (mut value, mut len) = ([0u16; 1024], 2048u32);
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, s.key().as_ptr(), wide("InstallLocation").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), value.as_mut_ptr() as _, &mut len) };
    (read == 0).then(|| PathBuf::from(String::from_utf16_lossy(&value[..(len as usize / 2).saturating_sub(1)]))).filter(|root| root.join("orkestri-next").is_dir())
}

/// The system's folder box, starting at the nearest folder of `start` that exists. None: cancelled.
fn pick_folder(owner: usize, start: &Path) -> Option<PathBuf> {
    use windows::Win32::{Foundation::HWND, System::Com::*, UI::Shell::*};
    use windows::core::HSTRING;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        if let Some(dir) = start.ancestors().find(|d| d.is_dir())
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir), None)
        {
            dialog.SetFolder(&item).ok();
        }
        dialog.Show(Some(HWND(owner as _))).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0 as _));
        path
    }
}

/// The root for a folder the person picked: an `Orkestri` folder inside it, unless it is one already.
fn root_in(picked: PathBuf) -> PathBuf {
    if picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Orkestri")) { picked } else { picked.join("Orkestri") }
}

/// Whether the setup can write in `root` (made when missing).
fn writable(root: &Path) -> std::io::Result<()> {
    fs::create_dir_all(root)?;
    let probe = root.join("orkestri-setup.probe");
    fs::write(&probe, b"")?;
    fs::remove_file(probe)
}

/// The welcome: Instalar, another folder (Alterar pasta…, not for an upgrade: it stays where it is) or Cancelar. The
/// root to install in, None: cancelled.
fn welcome(s: &Setup, ui: &Ui, upgrade: bool) -> Option<PathBuf> {
    const CHANGE: i32 = 101;
    let mut root = s.root.clone();
    let mut problem = None;
    loop {
        let text = match upgrade {
            true => t("O Orkestri instalado nesta pasta será atualizado. Seus dados são mantidos.", "The Orkestri installed in this folder will be updated. Your data is kept."),
            false => t("O Orkestri será instalado nesta pasta. Seus dados ficam ao lado dela e são mantidos nas atualizações.",
                "Orkestri will be installed in this folder. Your data stays beside it and is kept on updates."),
        };
        let mut list = vec![(GO, t("Instalar", "Install"))];
        if !upgrade {
            list.push((CHANGE, t("Alterar pasta…", "Change folder…")));
        }
        list.push((IDCANCEL, t("Cancelar", "Cancel")));
        let screen = Screen {
            title: format!("{} {VERSION}", t("Instalar o Orkestri", "Install Orkestri")),
            text: problem.take().unwrap_or_else(|| text.to_owned()),
            path: Some(root.join("orkestri-next").display().to_string()),
            buttons: buttons(&list),
            ..Default::default()
        };
        match ui.ask(screen).0 {
            GO => match writable(&root) {
                Ok(()) => return Some(root),
                Err(e) => problem = Some(format!("{} ({e}).", t("Não dá para gravar nesta pasta: escolha outra", "This folder cannot be written: choose another"))),
            },
            CHANGE => if let Some(picked) = pick_folder(ui.hwnd(), &root) {
                root = root_in(picked);
            },
            _ => return None,
        }
    }
}

/// Exit codes: 0 installed, 1 failed, 2 cancelled or Orkestri running.
fn install_flow(s: &Setup, ui: Option<&Ui>) -> i32 {
    // An upgrade goes where the install it replaces is (--root, for tests, names it).
    let before = (!s.test).then(|| installed(s)).flatten();
    let upgrade = before.is_some();
    let mut root = before.unwrap_or_else(|| s.root.clone());
    if let Some(ui) = ui {
        match welcome(&Setup { root, ..*s }, ui, upgrade) {
            Some(chosen) => root = chosen,
            None => return 2,
        }
    }
    let s = &Setup { root, ..*s };
    if !closed(s, ui) {
        return 2;
    }
    if !working(ui, format!("{} {VERSION}", t("Instalando o Orkestri", "Installing Orkestri")), |step| install(s, step)) {
        return 1;
    }
    let portals = webview2();
    let Some(ui) = ui else {
        if !portals {
            eprintln!("Portals need the WebView2 runtime: {WEBVIEW2}");
        }
        return 0;
    };
    let mut done = Screen {
        title: t("O Orkestri foi instalado", "Orkestri is installed").into(),
        text: t("Ele está no Menu Iniciar e na Área de Trabalho.", "It is in the Start menu and on the desktop.").into(),
        buttons: buttons(&[(GO, t("Abrir o Orkestri", "Open Orkestri")), (IDCANCEL, t("Fechar", "Close"))]),
        ..Default::default()
    };
    if !portals {
        done.text = t("Os portais precisam do Microsoft Edge WebView2 Runtime, que não está neste computador.", "Portals need the Microsoft Edge WebView2 Runtime, which this computer lacks.").into();
        done.link = Some((t("Baixar o WebView2", "Download WebView2").into(), WEBVIEW2.into()));
    }
    if ui.ask(done).0 == GO {
        Command::new(s.app().join("Orkestri.exe")).current_dir(s.app()).spawn().ok();
    }
    0
}

/// Exit codes: 0 uninstalled, 1 failed, 2 cancelled or Orkestri running. Silent keeps the data.
fn uninstall_flow(s: &Setup, ui: Option<&Ui>) -> i32 {
    let mut data = false;
    if let Some(ui) = ui {
        let ask = Screen {
            title: t("Desinstalar o Orkestri?", "Uninstall Orkestri?").into(),
            text: t("Remove o app, os atalhos e a entrada em Aplicativos instalados. Seus dados (conversas, terminais, configurações) ficam guardados, a menos que você marque a caixa abaixo.",
                "Removes the app, its shortcuts and its entry in Installed apps. Your data (chats, terminals, settings) is kept unless you tick the box below.").into(),
            check: Some(t("Apagar também os meus dados", "Also delete my data").into()),
            buttons: buttons(&[(GO, t("Desinstalar", "Uninstall")), (IDCANCEL, t("Cancelar", "Cancel"))]),
            ..Default::default()
        };
        let (pressed, checked) = ui.ask(ask);
        if pressed != GO {
            return 2;
        }
        data = checked;
    }
    if !closed(s, ui) {
        return 2;
    }
    if !working(ui, t("Desinstalando o Orkestri", "Uninstalling Orkestri").into(), |step| uninstall(s, data, step)) {
        return 1;
    }
    if let Some(ui) = ui {
        let kept = s.root.join("profiles");
        let mut done = Screen { title: t("O Orkestri foi desinstalado", "Orkestri is uninstalled").into(), buttons: buttons(&[(IDOK, t("Fechar", "Close"))]), ..Default::default() };
        if !data && kept.exists() {
            done.text = t("Seus dados continuam nesta pasta, para quando instalar de novo.", "Your data stays in this folder, for when you install it again.").into();
            done.path = Some(kept.display().to_string());
        }
        ui.ask(done);
    }
    match forget(s) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

pub fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let silent = args.iter().any(|a| a.eq_ignore_ascii_case("/S"));
    let me = env::current_exe().unwrap();
    let uninstalling = me.file_stem().is_some_and(|n| n.eq_ignore_ascii_case("uninstall"));
    let given = args.iter().position(|a| a == "--root").and_then(|i| args.get(i + 1)).map(|r| std::path::absolute(r).unwrap());
    let root = given.clone().unwrap_or_else(|| match uninstalling {
        true => me.parent().unwrap().to_path_buf(),
        false => PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join(r"Programs\Orkestri"),
    });
    let test = given.is_some();
    let s = Setup { root, name: if test { "Orkestri (teste)" } else { "Orkestri" }, test };
    let flow = if uninstalling { uninstall_flow } else { install_flow };
    std::process::exit(if silent { flow(&s, None) } else { ork_setup::run(ork_setup::SETUP, |ui| flow(&s, Some(ui))) });
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_copy_fills_the_bar_to_ninety_percent_in_order() {
        let total = 33_000_000;
        let shares: Vec<f32> = (0..=33).map(|mb| super::copied(mb * 1_000_000, total)).collect();
        assert_eq!(shares[0], 0.0);
        assert!((shares[33] - 0.9).abs() < 1e-6);
        assert!(shares.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(super::copied(0, 0), 0.0, "an empty setup does not divide by zero");
    }

    #[test]
    fn a_picked_folder_gets_an_orkestri_folder_unless_it_is_one() {
        use std::path::PathBuf;
        assert_eq!(super::root_in(PathBuf::from(r"D:\Apps")), PathBuf::from(r"D:\Apps\Orkestri"));
        assert_eq!(super::root_in(PathBuf::from(r"D:\")), PathBuf::from(r"D:\Orkestri"));
        assert_eq!(super::root_in(PathBuf::from(r"D:\Apps\orkestri")), PathBuf::from(r"D:\Apps\orkestri"));
    }
}
