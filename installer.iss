[Setup]
AppName=AI Lite
AppVersion=0.1.0
DefaultDirName={autopf}\AI Lite
DefaultGroupName=AI Lite
OutputBaseFilename=ai-lite-setup
OutputDir=target\installer
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest
ArchitecturesInstallIn64BitMode=x64compatible

[Files]
Source: "target\release\ai-lite.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\AI Lite"; Filename: "{app}\ai-lite.exe"
Name: "{autodesktop}\AI Lite"; Filename: "{app}\ai-lite.exe"

[Code]
var
  LangPage: TInputOptionWizardPage;

procedure InitializeWizard;
begin
  LangPage := CreateInputOptionPage(wpWelcome,
    'Language / 言語 / Ngôn ngữ',
    'Select the language of the application',
    '言語 / Ngôn ngữ / Language:', True, False);
  LangPage.Add('日本語');
  LangPage.Add('Tiếng Việt');
  LangPage.Add('English');
  LangPage.SelectedValueIndex := 0;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: String;
begin
  if CurStep = ssPostInstall then
  begin
    case LangPage.SelectedValueIndex of
      0: Code := 'ja';
      1: Code := 'vi';
    else
      Code := 'en';
    end;
    SaveStringToFile(ExpandConstant('{app}\lang.txt'), Code, False);
  end;
end;
