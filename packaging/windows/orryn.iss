#ifndef Version
  #error Pass /DVersion=1.2.3
#endif
#ifndef Files
  #error Pass /DFiles=<folder with orryn.exe>
#endif
#ifndef Out
  #define Out "."
#endif

[Setup]
AppId={{0E2BB372-1F46-4A8F-9864-5E058B2FD709}
AppName=Orryn
AppVersion={#Version}
AppVerName=Orryn {#Version}
AppPublisher=MFH Apps
AppPublisherURL=https://github.com/faizhussain7/orryn
AppSupportURL=https://github.com/faizhussain7/orryn/issues
AppUpdatesURL=https://github.com/faizhussain7/orryn/releases
VersionInfoVersion={#Version}
UninstallDisplayName=Orryn
UninstallDisplayIcon={app}\orryn.exe

DefaultDirName={autopf}\Orryn
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no

DisableWelcomePage=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ShowLanguageDialog=no

WizardStyle=modern dark hidebevels includetitlebar
WizardBackColor=#161617
WizardImageFile=wizard-202.png,wizard-336.png,wizard-430.png,wizard-534.png
WizardImageBackColor=#161617
WizardSmallImageFile=corner-58.png,corner-97.png,corner-124.png,corner-159.png
WizardSmallImageBackColor=none
SetupIconFile=orryn.ico

Compression=lzma2/max
SolidCompression=yes
LZMAUseSeparateProcess=yes
OutputDir={#Out}
OutputBaseFilename=Orryn-{#Version}-windows-x64-setup

[Messages]
SetupAppTitle=Orryn Setup
SetupWindowTitle=Orryn Setup
WelcomeLabel1=Welcome to Orryn
WelcomeLabel2=An AI that runs on this PC, so your chats stay with you.%n%nSetup installs version {#Version} for your Windows account only. It does not need an administrator.
WizardSelectTasks=Shortcuts
SelectTasksDesc=Orryn is always in the Start menu.
SelectTasksLabel2=Choose anything else you want, then select Install.
WizardInstalling=Installing Orryn
InstallingLabel=This only takes a moment.
FinishedHeadingLabel=Orryn is ready
FinishedLabel=When it opens, choose a model to download. After that, chatting works without the internet.
FinishedLabelNoIcons=When it opens, choose a model to download. After that, chatting works without the internet.
ClickFinish=
ConfirmUninstall=Remove Orryn from this PC?%n%nYour chats and downloaded models stay in AppData\Local\Orryn. Delete that folder too if you do not want to keep them.
UninstalledAll=Orryn was removed.

[Tasks]
Name: desktop; Description: "Add Orryn to the desktop"

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Orryn"; Filename: "{app}\orryn.exe"
Name: "{autodesktop}\Orryn"; Filename: "{app}\orryn.exe"; Tasks: desktop

[Run]
Filename: "{app}\orryn.exe"; Description: "Open Orryn"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\*.dll"
Type: files; Name: "{app}\*.orryn-old"
