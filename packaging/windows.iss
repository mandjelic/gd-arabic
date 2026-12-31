; Build from the repository with ISCC /DVersion=0.2.0 packaging\windows.iss
[Setup]
AppId=gd-arabic
AppName=gd-arabic
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\gd-arabic
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\dist
OutputBaseFilename=gd-arabic-windows-x86_64-setup
LicenseFile=..\LICENSE
WizardStyle=modern
Compression=lzma2

[Files]
Source: "..\target\release\gd-arabic.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\README.md"; DestDir: "{app}"
Source: "Windows.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\gd-arabic\Connect GoldenDict"; Filename: "{cmd}"; Parameters: "/K gd-arabic.exe setup"; WorkingDir: "{app}"
Name: "{autoprograms}\gd-arabic\Set up video"; Filename: "{cmd}"; Parameters: "/K gd-arabic.exe setup-video"; WorkingDir: "{app}"
Name: "{autoprograms}\gd-arabic\Setup instructions"; Filename: "{app}\Windows.txt"
Name: "{autoprograms}\gd-arabic\Anki receiver"; Filename: "{app}\gd-arabic.exe"; Parameters: "--anki-receiver"
Name: "{autoprograms}\gd-arabic\Command prompt"; Filename: "{cmd}"; WorkingDir: "{app}"

[Run]
Filename: "{cmd}"; Parameters: "/K gd-arabic.exe setup"; WorkingDir: "{app}"; Flags: postinstall skipifsilent nowait; Description: "Connect GoldenDict (add your dictionaries and quit GoldenDict first)"
Filename: "{app}\Windows.txt"; Flags: shellexec postinstall skipifsilent nowait unchecked; Description: "Show GoldenDict setup instructions"

[Code]
function RunTool(ProgramPath, Args: String): Boolean;
var
  Status: Integer;
begin
  Result := Exec(ProgramPath, Args, ExpandConstant('{tmp}'), SW_HIDE, ewWaitUntilTerminated, Status)
            and (Status = 0);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Src, Args: String;
begin
  Src := ExpandConstant('{localappdata}\gd-arabic\src\');
  if not FileExists(Src + 'morphology.db') then begin
    Result := 'Could not download the CAMeL Lab database. Check your connection and retry.';
    if not RunTool(ExpandConstant('{sys}\curl.exe'),
      '-fsSL --proto "=https" --retry 2 -o data.zip https://github.com/CAMeL-Lab/camel-tools-data/releases/download/2022.03.21/morphology_db_calima-msa-r13-0.4.0.zip') then exit;
    Result := 'Could not extract or verify the CAMeL Lab database.';
    if not RunTool(ExpandConstant('{sys}\tar.exe'), '-xf data.zip LICENSE morphology.db') then exit;
    if CompareText(GetSHA256OfFile(ExpandConstant('{tmp}\morphology.db')),
      '195bc25a333237a2126470da888d7936b59ed3729f9210e0a4194ba43497dd70') <> 0 then exit;
    if CompareText(GetSHA256OfFile(ExpandConstant('{tmp}\LICENSE')),
      '7a71f85f07e46759dcc1c16dba64352d9932447759cf71ca3deae3729d85d23e') <> 0 then exit;
    Result := 'Could not save the database to ' + Src;
    if not ForceDirectories(Src) then exit;
    if not CopyFile(ExpandConstant('{tmp}\LICENSE'), Src + 'LICENSE', False) then exit;
    if not CopyFile(ExpandConstant('{tmp}\morphology.db'), Src + 'morphology.db', True) then exit;
  end;
  Result := 'Could not compile the database. Close GoldenDict and check ' + Src;
  if not FileExists(ExpandConstant('{tmp}\gd-arabic.exe')) then
    ExtractTemporaryFile('gd-arabic.exe');
  Args := 'build-data --db "' + Src + 'morphology.db"';
  if FileExists(Src + 'roots.tsv') then
    Args := Args + ' --root-evidence "' + Src + 'roots.tsv"';
  if RunTool(ExpandConstant('{tmp}\gd-arabic.exe'), Args) then Result := '';
end;
