use super::*;
use std::{path::Path, process::Command, sync::Arc};

#[derive(Clone)]
pub struct Program {
    pub name: &'static str,
    pub path: PathBuf,
    pub icon: Option<Arc<RenderImage>>,
    pub target: Target,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    Both,
    Folder,
    File,
}

impl Program {
    pub fn open(&self, path: &Path) -> io::Result<()> {
        let mut command = Command::new(&self.path);
        match self.name {
            "Terminal" => {
                command.arg("-d").arg(path);
            }
            "PowerShell" => {
                command.args(["-NoExit", "-WorkingDirectory"]).arg(path);
            }
            "Git Bash" | "Git GUI" | "Linux terminal" => {
                command.current_dir(path);
            }
            _ => {
                command.arg(path);
            }
        }
        command.spawn().map(drop)
    }
}

pub fn discover() -> Vec<Program> {
    use Target::*;
    let mut apps = Vec::new();
    let mut roots = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect::<Vec<_>>();
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(p) = std::env::var_os(var) {
                roots.push(p.into());
            }
        }
        if let Some(home) = std::env::home_dir() {
            roots.push(home.join("AppData/Local"))
        }
        if let Some(dir) = crate::shell::seven_zip() {
            roots.push(dir)
        }
    }
    #[cfg(not(windows))]
    roots.extend([
        PathBuf::from("/usr/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
    ]);
    let mut add = |name, target, paths: &[&str]| {
        if let Some(path) = paths
            .iter()
            .find_map(|p| roots.iter().map(|dir| dir.join(p)).find(|p| p.is_file()))
        {
            let path = std::path::absolute(&path).unwrap_or(path);
            apps.push(Program {
                name,
                path,
                icon: None,
                target,
            });
        }
    };
    #[cfg(windows)]
    {
        add(
            "Terminal",
            Folder,
            &["wt.exe", "Microsoft/WindowsApps/wt.exe"],
        );
        add(
            "VS Code",
            Both,
            &[
                "Programs/Microsoft VS Code/Code.exe",
                "Microsoft VS Code/Code.exe",
                "../Code.exe",
            ],
        );
        add(
            "Zed",
            Both,
            &["../zed.exe", "zed.exe", "Programs/Zed/Zed.exe"],
        );
        add("Notepad", File, &["notepad.exe"]);
        add("PowerShell", Folder, &["PowerShell/7/pwsh.exe", "pwsh.exe"]);
        add("Git Bash", Folder, &["../git-bash.exe", "Git/git-bash.exe"]);
        add("Git GUI", Folder, &["git-gui.exe", "Git/cmd/git-gui.exe"]);
        add("7-Zip", Both, &["7zFM.exe", "7-Zip/7zFM.exe"]);
        add(
            "WizTree",
            Folder,
            &["WizTree/WizTree64.exe", "WizTree/WizTree.exe"],
        );
        add("PyCharm", Both, &["pycharm64.exe"]);
        if let Ok(icons) = std::thread::spawn(move || {
            crate::shell::apartment(|| {
                for program in &mut apps {
                    program.icon = crate::shell::icon(&program.path)
                        .map(|frame| Arc::new(RenderImage::new(vec![frame])))
                }
                Ok(apps)
            })
        })
        .join()
        {
            return icons.unwrap_or_default();
        }
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        add("VS Code", Both, &["code"]);
        add("Zed", Both, &["zed"]);
        add(
            "Linux terminal",
            Folder,
            &["x-terminal-emulator", "gnome-terminal", "konsole"],
        );
        add("Text editor", File, &["gedit", "kate", "mousepad"]);
        apps
    }
}

#[cfg(windows)]
impl Browser {
    pub(super) fn windows_menu(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        let paths = self.paths();
        let generation = self.generation;
        let task = cx.background_executor().spawn(async move {
            std::thread::spawn(move || {
                crate::shell::show(&folder, &paths).map_err(|e| e.to_string())
            })
            .join()
            .unwrap_or_else(|_| Err("Windows menu closed unexpectedly".into()))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(true) => this.reload(cx),
                    Ok(false) => {}
                    Err(error) => {
                        this.message = error;
                        cx.notify()
                    }
                }
            });
        })
        .detach()
    }
}
