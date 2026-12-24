; The Windows setup (ADR-0226), compiled by Inno Setup 6.
;
;   iscc /DVersion=1.2.3 /DPayload=<staged folder> /O<output folder> packaging\windows\seized-schematic.iss
;
; Its unattended parameters are Inno Setup's own (/SILENT, /VERYSILENT, /LANG, /DIR, /TYPE, /TASKS,
; /SAVEINF, /LOADINF, /LOG) and the ones of [Code]; docs/deployment.md lists them.

#ifndef Version
  #error Give /DVersion=<major.minor.patch>
#endif
#ifndef Payload
  #error Give /DPayload=<folder made by packaging/stage.sh>
#endif
; Versions of one series (major.minor) replace each other; another series installs beside them.
#define Core Pos("-", Version) > 0 ? Copy(Version, 1, Pos("-", Version) - 1) : Version
#define Series Copy(Core, 1, RPos(".", Core) - 1)

[Setup]
AppId=SeizedSchematic-{#Series}
AppName=Seized Schematic {#Series}
AppVersion={#Version}
AppVerName=Seized Schematic {#Version}
AppPublisher=Seized Software
AppPublisherURL=https://seizedsoftware.com/p/seized-schematic
VersionInfoVersion={#Core}
DefaultDirName={autopf}\Seized Schematic {#Series}
DisableDirPage=no
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableReadyPage=no
; No administrator needed; /ALLUSERS installs for every user of the computer.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
ChangesAssociations=yes
ShowLanguageDialog=yes
InfoBeforeFile=information-en.txt
#if FileExists(SourcePath + "\..\..\LICENSE")
LicenseFile=..\..\LICENSE
#endif
SetupIconFile=..\icons\seized-schematic.ico
UninstallDisplayIcon={app}\seized-schematic.exe
OutputBaseFilename=seized-schematic-{#Version}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
UninstallLogging=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"; InfoBeforeFile: "information-de.txt"

[Messages]
en.WizardSelectComponents=Choose a variant
en.SelectComponentsDesc=How will this installation be used?
en.SelectComponentsLabel2=Stand-alone: program, settings and projects on this computer. Shared: the program on a file share, settings and projects with each user. The job server and its workers are the same programs started with other options.
de.WizardSelectComponents=Variante wählen
de.SelectComponentsDesc=Wie wird diese Installation verwendet?
de.SelectComponentsLabel2=Einzelplatz: Programm, Einstellungen und Projekte auf diesem Computer. Gemeinsam: das Programm auf einer Dateifreigabe, Einstellungen und Projekte bei jedem Benutzer. Job-Server und Worker sind dieselben Programme mit anderen Startoptionen.

[CustomMessages]
en.Standalone=Stand-alone
de.Standalone=Einzelplatz
en.Shared=Shared
de.Shared=Gemeinsam
en.Programs=Seized Schematic, command-line tool and server
de.Programs=Seized Schematic, Kommandozeilenprogramm und Server
en.StartMenu=Create start menu entries
de.StartMenu=Einträge im Startmenü anlegen
en.SeatIcons=Create desktop icons to administer a seat server
de.SeatIcons=Desktopsymbole zum Verwalten eines Platzservers anlegen
en.SeatAdministration=Seat server administration
de.SeatAdministration=Platzserver verwalten
en.SeatMonitor=Seat monitor
de.SeatMonitor=Platzmonitor
en.Associate=Open project files (.ssch) with Seized Schematic
de.Associate=Projektdateien (.ssch) mit Seized Schematic öffnen
en.Demo=Install the demo project
de.Demo=Demoprojekt installieren
en.Project=Seized Schematic project
de.Project=Seized-Schematic-Projekt
en.DefaultsFailed=The default settings could not be written:
de.DefaultsFailed=Die Voreinstellungen konnten nicht geschrieben werden:

[Types]
Name: "standalone"; Description: "{cm:Standalone}"
Name: "shared"; Description: "{cm:Shared}"

[Components]
Name: "program"; Description: "{cm:Programs}"; Types: standalone shared; Flags: fixed

[Tasks]
Name: "startmenu"; Description: "{cm:StartMenu}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
Name: "seaticons"; Description: "{cm:SeatIcons}"; Flags: unchecked
Name: "associate"; Description: "{cm:Associate}"
Name: "demo"; Description: "{cm:Demo}"

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion
; A startup file the administrator changed survives an update.
Source: "shared.ini"; DestDir: "{app}"; DestName: "seized-schematic.ini"; Flags: onlyifdoesntexist; Check: IsShared

[Icons]
Name: "{group}\Seized Schematic"; Filename: "{app}\seized-schematic.exe"; Tasks: startmenu
Name: "{group}\{cm:UninstallProgram,Seized Schematic}"; Filename: "{uninstallexe}"; Tasks: startmenu
Name: "{autodesktop}\Seized Schematic {#Series}"; Filename: "{app}\seized-schematic.exe"; Tasks: desktopicon
Name: "{autodesktop}\{cm:SeatAdministration}"; Filename: "{app}\seized-schematic.exe"; Parameters: "--seat-administration"; Tasks: seaticons
Name: "{autodesktop}\{cm:SeatMonitor}"; Filename: "{app}\seized-schematic.exe"; Parameters: "--seat-monitor"; Tasks: seaticons

[Registry]
Root: HKA; Subkey: "Software\Classes\.ssch\OpenWithProgids"; ValueType: string; ValueName: "SeizedSchematic.Project.{#Series}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ssch"; ValueType: string; ValueName: ""; ValueData: "SeizedSchematic.Project.{#Series}"; Flags: uninsclearvalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\SeizedSchematic.Project.{#Series}"; ValueType: string; ValueName: ""; ValueData: "{cm:Project}"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\SeizedSchematic.Project.{#Series}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\seized-schematic.exe,0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\SeizedSchematic.Project.{#Series}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\seized-schematic.exe"" ""%1"""; Tasks: associate

[Run]
Filename: "{app}\seized-schematic-cli.exe"; Parameters: "admin demo-model ""{app}\demo\demo.sscm"""; Flags: runhidden; Tasks: demo; BeforeInstall: MakeDemoFolder
Filename: "{app}\seized-schematic.exe"; Description: "{cm:LaunchProgram,Seized Schematic}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\seized-schematic.defaults.toml"
Type: files; Name: "{app}\seized-schematic.ini"
Type: filesandordirs; Name: "{app}\demo"
Type: dirifempty; Name: "{app}"

[Code]
const
  { The section of an inf file with the parameters Inno Setup does not know. }
  Section = 'Seized Schematic';

{ Parameter Name of the command line, else of the file /LOADINF names. }
function Given(Name: String): String;
begin
  Result := ExpandConstant('{param:' + Name + '|}');
  if (Result = '') and (ExpandConstant('{param:LOADINF|}') <> '') then
    Result := GetIniString(Section, Name, '', ExpandFileName(ExpandConstant('{param:LOADINF|}')));
end;

function IsShared: Boolean;
begin
  Result := WizardSetupType(False) = 'shared';
end;

procedure MakeDemoFolder;
begin
  ForceDirectories(ExpandConstant('{app}\demo'));
end;

function Quoted(Value: String): String;
begin
  Result := ' "' + Value + '"';
end;

{ The defaults every user starts from (HLIB-001): written by the command-line tool, which checks
  them. Nothing given on an update leaves the file as it is. }
procedure WriteDefaults;
var
  Arguments, Language: String;
  Output: TExecOutput;
  Code: Integer;
begin
  Arguments := '';
  if Given('SETTINGS') <> '' then
    Arguments := Arguments + ' --import' + Quoted(ExpandFileName(Given('SETTINGS')));
  Language := Given('PROGRAMLANG');
  if (Language = '') and not FileExists(ExpandConstant('{app}\seized-schematic.defaults.toml')) then
    Language := ActiveLanguage;
  if Language <> '' then
    Arguments := Arguments + ' --language ' + Language;
  if Given('PROJECTS') <> '' then
    Arguments := Arguments + ' --set' + Quoted('user.projects_dir=' + Given('PROJECTS'));
  if Given('TEMPLATES') <> '' then
    Arguments := Arguments + ' --set' + Quoted('user.templates_dir=' + Given('TEMPLATES'));
  if Arguments = '' then
    exit;
  if not ExecAndCaptureOutput(ExpandConstant('{app}\seized-schematic-cli.exe'), 'admin defaults' + Arguments,
    ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code, Output) or (Code <> 0) then
    { Ends the setup with an error: a rollout must not report success with other settings. }
    RaiseException(CustomMessage('DefaultsFailed') + #13#10 + StringJoin(#13#10, Output.StdErr));
end;

procedure SaveGiven(Name: String);
begin
  if Given(Name) <> '' then
    SetIniString(Section, Name, Given(Name), ExpandFileName(ExpandConstant('{param:SAVEINF}')));
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    WriteDefaults;
  if (CurStep = ssDone) and (ExpandConstant('{param:SAVEINF|}') <> '') then
  begin
    SaveGiven('SETTINGS');
    SaveGiven('PROGRAMLANG');
    SaveGiven('PROJECTS');
    SaveGiven('TEMPLATES');
  end;
end;
