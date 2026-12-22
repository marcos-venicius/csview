; The Windows installer (NFR-12). Built by .github/workflows/windows.yml with
;
;     ISCC /DCsviewVersion=<version> windows\csview.iss
;
; so the version stays where every other copy of it comes from, Cargo.toml.
;
; Everything here is per-user on purpose: no administrator prompt, no HKLM,
; and nothing outside the current profile.

#ifndef CsviewVersion
  #define CsviewVersion "0.0.0"
#endif

[Setup]
; Generated once. Changing it would make the next installer a second
; application rather than an upgrade of this one, and leave the old copy
; installed with no way to reach its uninstaller.
AppId={{BD666BD2-70FD-4BEB-BB2E-734A0730C8D7}
AppName=csview
AppVersion={#CsviewVersion}
AppPublisher=Marcos Venicius
AppPublisherURL=https://github.com/marcos-venicius/csview
AppSupportURL=https://github.com/marcos-venicius/csview/issues
VersionInfoVersion={#CsviewVersion}

; Per-user: %LOCALAPPDATA%\Programs is where an application installs itself
; when it is not asking for the machine, and PrivilegesRequired=lowest keeps
; Windows from asking for an administrator.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\csview
DefaultGroupName=csview
DisableProgramGroupPage=yes
DisableDirPage=auto

; x64compatible, so that it also installs on ARM64 Windows, which runs an
; x64 program under emulation. Needs Inno Setup 6.3 or newer.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

; The window is WebView2, which is Windows 10 and later: better refused here
; than installed and then not starting.
MinVersion=10.0

; Tells Windows the installer touches file associations, so that the shell
; refreshes them.
ChangesAssociations=yes

OutputDir=Output
OutputBaseFilename=csview-setup-x64
SetupIconFile=..\assets\csview.ico
UninstallDisplayIcon={app}\csview.exe
UninstallDisplayName=csview
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

; No LicenseFile: the MIT license asks nothing of the person installing, so
; the installer shows no page to accept it, as mark's does not.

; The installer speaks the languages csview does; Windows' own language
; picks one.
[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Files]
; The binary exactly as cargo built it: the workflow checks these bytes
; (static CRT, no WebView2Loader, GUI subsystem, the icon).
Source: "..\target\release\csview.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\csview"; Filename: "{app}\csview.exe"

[Registry]
; The ProgId: what csview is, how to start it, and the icon of a file it
; opens. Under HKCU, so that none of it needs an administrator and an
; uninstall leaves nothing behind.
Root: HKCU; Subkey: "Software\Classes\csview.Document"; ValueType: string; ValueName: ""; ValueData: "CSV file"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\csview.Document\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\csview.exe,0"
Root: HKCU; Subkey: "Software\Classes\csview.Document\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\csview.exe"" ""%1"""

; The same command under Applications, which puts csview in the "Open with"
; list on its own.
Root: HKCU; Subkey: "Software\Classes\Applications\csview.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "csview"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Applications\csview.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\csview.exe"" ""%1"""

; One empty value per extension: OpenWithProgids adds csview to "Open with"
; without taking the extension over. The default app is UserChoice, which an
; installer cannot write: the user picks csview once, with "Always".
Root: HKCU; Subkey: "Software\Classes\.csv\OpenWithProgids"; ValueType: string; ValueName: "csview.Document"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.tsv\OpenWithProgids"; ValueType: string; ValueName: "csview.Document"; ValueData: ""; Flags: uninsdeletevalue

[Code]
const
  SHCNE_ASSOCCHANGED = $08000000;
  SHCNF_IDLIST = $0000;

procedure SHChangeNotify(wEventId: Integer; uFlags: Cardinal; dwItem1, dwItem2: Cardinal);
  external 'SHChangeNotify@shell32.dll stdcall';

// Explorer keeps its own copy of the associations and would show the old
// ones until the next sign-in.
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, 0, 0);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, 0, 0);
end;
