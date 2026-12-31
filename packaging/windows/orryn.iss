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
WizardImageBackColor=#1F1F21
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
WelcomeLabel2=An AI that runs on this PC, so your chats stay with you.%n%nThis installs version {#Version} for your Windows account only and adds it to the Start menu. It does not need an administrator.
ClickNext=
WizardInstalling=Installing Orryn
InstallingLabel=This only takes a moment.
FinishedHeadingLabel=Orryn is ready
FinishedLabel=When it opens, choose a model to download. After that, chatting works without the internet.
FinishedLabelNoIcons=When it opens, choose a model to download. After that, chatting works without the internet.
ClickFinish=
ConfirmUninstall=Remove Orryn from this PC?%n%nYour chats and downloaded models stay in AppData\Local\Orryn. Delete that folder too if you do not want to keep them.
UninstalledAll=Orryn was removed.

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Orryn"; Filename: "{app}\orryn.exe"
Name: "{autodesktop}\Orryn"; Filename: "{app}\orryn.exe"; Check: OnDesktop

[Run]
Filename: "{app}\orryn.exe"; Description: "Open Orryn"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\schtasks.exe"; Parameters: "/Delete /TN ""Orryn routines"" /F"; Flags: runhidden; RunOnceId: "Routines"

[UninstallDelete]
Type: files; Name: "{app}\*.dll"
Type: files; Name: "{app}\*.orryn-old"

[Code]
var
  Desktop: TNewCheckBox;

procedure InitializeWizard;
begin
  WizardForm.WelcomeLabel2.Height := ScaleY(112);
  Desktop := TNewCheckBox.Create(WizardForm);
  Desktop.Parent := WizardForm.WelcomePage;
  Desktop.Left := WizardForm.WelcomeLabel2.Left;
  Desktop.Top := WizardForm.WelcomeLabel2.Top + WizardForm.WelcomeLabel2.Height;
  Desktop.Width := WizardForm.WelcomeLabel2.Width;
  Desktop.Height := ScaleY(20);
  Desktop.Caption := 'Add Orryn to the desktop too';
  Desktop.Checked := True;
  WizardForm.FilenameLabel.Visible := False;
end;

function OnDesktop: Boolean;
begin
  Result := Desktop.Checked;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpWelcome then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
end;
