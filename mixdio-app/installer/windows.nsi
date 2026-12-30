; SPDX-License-Identifier: GPL-3.0-only
; Copyright (C) 2026 Tremors and contributors
Unicode true
Target amd64-unicode
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 32

!include "x64.nsh"
!include "WinVer.nsh"
!include "Sections.nsh"
!include "LogicLib.nsh"

!define ART "${REPOSITORY_ROOT}/mixdio-app/installer/art"
!include "look.nsh"
!insertmacro Look ""
!insertmacro Look "un."

!define APP_NAME "Mixdio"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mixdio"
; Until version 0.1.8 the app was called Tremors Music and installed beside this one.
!define EARLIER_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TremorsMusic"
!define CLASSES "Software\Classes"
!define CAPABILITIES "Software\Tremors\Mixdio\Capabilities"
!define SHCNE_ASSOCCHANGED 0x08000000

; Every file type below, for offering Mixdio in "Open with". Video containers that rarely hold
; music are left out. A test in the desktop crate compares this list to what the app reads.
!macro ForEachType ACTION
    !insertmacro ${ACTION} "mp3" "Mixdio.Audio"
    !insertmacro ${ACTION} "mp2" "Mixdio.Audio"
    !insertmacro ${ACTION} "mp1" "Mixdio.Audio"
    !insertmacro ${ACTION} "mpa" "Mixdio.Audio"
    !insertmacro ${ACTION} "flac" "Mixdio.Audio"
    !insertmacro ${ACTION} "wav" "Mixdio.Audio"
    !insertmacro ${ACTION} "wave" "Mixdio.Audio"
    !insertmacro ${ACTION} "bwf" "Mixdio.Audio"
    !insertmacro ${ACTION} "rf64" "Mixdio.Audio"
    !insertmacro ${ACTION} "aif" "Mixdio.Audio"
    !insertmacro ${ACTION} "aiff" "Mixdio.Audio"
    !insertmacro ${ACTION} "aifc" "Mixdio.Audio"
    !insertmacro ${ACTION} "caf" "Mixdio.Audio"
    !insertmacro ${ACTION} "ogg" "Mixdio.Audio"
    !insertmacro ${ACTION} "oga" "Mixdio.Audio"
    !insertmacro ${ACTION} "opus" "Mixdio.Audio"
    !insertmacro ${ACTION} "m4a" "Mixdio.Audio"
    !insertmacro ${ACTION} "m4b" "Mixdio.Audio"
    !insertmacro ${ACTION} "m4r" "Mixdio.Audio"
    !insertmacro ${ACTION} "aac" "Mixdio.Audio"
    !insertmacro ${ACTION} "alac" "Mixdio.Audio"
    !insertmacro ${ACTION} "mka" "Mixdio.Audio"
    !insertmacro ${ACTION} "weba" "Mixdio.Audio"
    !insertmacro ${ACTION} "wv" "Mixdio.Audio"
    !insertmacro ${ACTION} "ape" "Mixdio.Audio"
    !insertmacro ${ACTION} "tta" "Mixdio.Audio"
    !insertmacro ${ACTION} "au" "Mixdio.Audio"
    !insertmacro ${ACTION} "snd" "Mixdio.Audio"
    !insertmacro ${ACTION} "w64" "Mixdio.Audio"
    !insertmacro ${ACTION} "dsf" "Mixdio.Audio"
    !insertmacro ${ACTION} "dff" "Mixdio.Audio"
    !insertmacro ${ACTION} "cue" "Mixdio.Playlist"
    !insertmacro ${ACTION} "m3u" "Mixdio.Playlist"
    !insertmacro ${ACTION} "m3u8" "Mixdio.Playlist"
!macroend

; Only offers Mixdio. The app that opens a file by default is the listener's choice in Windows.
!macro OfferType EXTENSION PROGID
    WriteRegStr HKCU "${CLASSES}\.${EXTENSION}\OpenWithProgids" "${PROGID}" ""
    WriteRegStr HKCU "${CLASSES}\Applications\mixdio.exe\SupportedTypes" ".${EXTENSION}" ""
    WriteRegStr HKCU "${CAPABILITIES}\FileAssociations" ".${EXTENSION}" "${PROGID}"
!macroend

; Other apps share the extension's key, so only what Mixdio wrote there goes.
!macro WithdrawType EXTENSION PROGID
    DeleteRegValue HKCU "${CLASSES}\.${EXTENSION}\OpenWithProgids" "${PROGID}"
    DeleteRegKey /ifempty HKCU "${CLASSES}\.${EXTENSION}\OpenWithProgids"
    DeleteRegKey /ifempty HKCU "${CLASSES}\.${EXTENSION}"
!macroend

!macro WithdrawFiles
    !insertmacro ForEachType WithdrawType
    DeleteRegKey HKCU "${CLASSES}\Mixdio.Audio"
    DeleteRegKey HKCU "${CLASSES}\Mixdio.Playlist"
    DeleteRegKey HKCU "${CLASSES}\Applications\mixdio.exe"
    DeleteRegValue HKCU "Software\RegisteredApplications" "Mixdio"
    DeleteRegKey HKCU "Software\Tremors\Mixdio"
    DeleteRegKey /ifempty HKCU "Software\Tremors"
!macroend

!macro DescribeKind PROGID LABEL
    WriteRegStr HKCU "${CLASSES}\${PROGID}" "" "${LABEL}"
    WriteRegStr HKCU "${CLASSES}\${PROGID}\DefaultIcon" "" "$INSTDIR\mixdio.exe,0"
    WriteRegStr HKCU "${CLASSES}\${PROGID}\shell" "" "open"
    WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\open" "FriendlyAppName" "${APP_NAME}"
    WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\open" "MultiSelectModel" "Player"
    WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\open\command" "" '"$INSTDIR\mixdio.exe" "%1"'
    WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\enqueue" "" "Add to Mixdio queue"
    WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\enqueue" "MultiSelectModel" "Player"
    WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\enqueue\command" "" '"$INSTDIR\mixdio.exe" --enqueue "%1"'
!macroend

; Explorer keeps old icons and menus until it hears about changes.
!macro TellExplorer
    System::Call 'shell32::SHChangeNotify(i ${SHCNE_ASSOCCHANGED}, i 0, p 0, p 0)'
!macroend

; A running app cannot be replaced or removed. Opening it for writing finds out.
!macro WaitUntilClosed PREFIX
Function ${PREFIX}WaitUntilClosed
    retry:
        IfFileExists "$INSTDIR\mixdio.exe" 0 closed
        ClearErrors
        FileOpen $0 "$INSTDIR\mixdio.exe" a
        IfErrors running
        FileClose $0
        Goto closed
    running:
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Mixdio is still running. Quit it, then try again.$\r$\n$\r$\nIt may be playing in the notification area next to the clock." /SD IDCANCEL IDRETRY retry
        SetErrorLevel 2
        Abort "Mixdio is still running."
    closed:
FunctionEnd
!macroend
!insertmacro WaitUntilClosed ""
!insertmacro WaitUntilClosed "un."

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUTPUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Mixdio"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "FileVersion" "${APP_VERSION}.0"
VIAddVersionKey "FileDescription" "Mixdio Windows Installer"
VIAddVersionKey "LegalCopyright" "Copyright 2026 Tremors and contributors; GPL-3.0-only"

Icon "${REPOSITORY_ROOT}/assets/Mixdio.ico"
UninstallIcon "${REPOSITORY_ROOT}/assets/Mixdio.ico"
Caption "Install Mixdio"
UninstallCaption "Remove Mixdio"

Var Installed ; The version that is there already
Var Earlier ; The folder of Tremors Music
Var EarlierBox
Var DesktopBox
Var FilesBox
Var FoldersBox
Var FolderText
Var OpenApp

Page custom OptionsPage OptionsDone
Page instfiles "" ProgressShown
Page custom ReadyPage ReadyDone
UninstPage custom un.AskPage un.AskDone
UninstPage instfiles "" un.ProgressShown
UninstPage custom un.GonePage un.EndPage
LoadLanguageFile "${NSISDIR}/Contrib/Language files/English.nlf"

; Its own uninstaller leaves the library, which Mixdio brings over when it starts. This comes first,
; because both apps may be in the same folder.
Section "Replace Tremors Music" SectionEarlier
    Call WaitUntilClosed
    IfFileExists "$Earlier\Uninstall.exe" 0 done
    Call WaitUntilEarlierClosed
    ; Told its folder, the uninstaller stays there and can be waited for.
    ClearErrors
    ExecWait '"$Earlier\Uninstall.exe" /S _?=$Earlier' $0
    ${If} ${Errors}
    ${OrIf} $0 <> 0
    ${OrIf} ${FileExists} "$Earlier\tremors-music.exe"
        ${If} ${Silent}
            SetErrorLevel 1
            Abort "Could not remove Tremors Music."
        ${Else}
            MessageBox MB_OK|MB_ICONEXCLAMATION "Tremors Music could not be removed automatically. Mixdio will still be installed." /SD IDOK
        ${EndIf}
    ${Else}
        Delete "$Earlier\Uninstall.exe"
        RMDir "$Earlier"
    ${EndIf}
    done:
SectionEnd

Section "Mixdio" SectionApp
    SectionIn RO
    Call WaitUntilClosed
    SetOutPath "$INSTDIR"
    File "${PAYLOAD_DIR}\mixdio.exe"
    File "${PAYLOAD_DIR}\LICENSE.md"
    File "${PAYLOAD_DIR}\SOURCE.txt"
    File "${PAYLOAD_DIR}\NSIS-LICENSES.txt"
    File "${PAYLOAD_DIR}\THIRD-PARTY.txt"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateDirectory "$SMPROGRAMS\Mixdio"
    CreateShortcut "$SMPROGRAMS\Mixdio\Mixdio.lnk" "$INSTDIR\mixdio.exe"
    CreateShortcut "$SMPROGRAMS\Mixdio\Uninstall Mixdio.lnk" "$INSTDIR\Uninstall.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Tremors"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\mixdio.exe,0"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '$\"$INSTDIR\Uninstall.exe$\" /S'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/qtremors/mixdio"
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" ${INSTALLED_SIZE_KB}
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Desktop shortcut" SectionDesktop
    CreateShortcut "$DESKTOP\Mixdio.lnk" "$INSTDIR\mixdio.exe"
SectionEnd

Section "Open music files" SectionFiles
    !insertmacro DescribeKind "Mixdio.Audio" "Audio file"
    !insertmacro DescribeKind "Mixdio.Playlist" "Playlist"
    WriteRegStr HKCU "${CLASSES}\Applications\mixdio.exe" "FriendlyAppName" "${APP_NAME}"
    WriteRegStr HKCU "${CLASSES}\Applications\mixdio.exe\shell\open\command" "" '"$INSTDIR\mixdio.exe" "%1"'
    WriteRegStr HKCU "${CAPABILITIES}" "ApplicationName" "${APP_NAME}"
    WriteRegStr HKCU "${CAPABILITIES}" "ApplicationDescription" "Music player"
    WriteRegStr HKCU "${CAPABILITIES}" "ApplicationIcon" "$INSTDIR\mixdio.exe,0"
    WriteRegStr HKCU "Software\RegisteredApplications" "Mixdio" "${CAPABILITIES}"
    !insertmacro ForEachType OfferType
    !insertmacro TellExplorer
SectionEnd

Section /o "Play folders from their menu" SectionFolders
    WriteRegStr HKCU "${CLASSES}\Directory\shell\Mixdio" "" "Play with Mixdio"
    WriteRegStr HKCU "${CLASSES}\Directory\shell\Mixdio" "Icon" "$INSTDIR\mixdio.exe,0"
    WriteRegStr HKCU "${CLASSES}\Directory\shell\Mixdio\command" "" '"$INSTDIR\mixdio.exe" "%1"'
    !insertmacro TellExplorer
SectionEnd

; Remove previously installed shortcuts or shell entries when unchecked on a reinstall or update.
Section "-Unselected"
    SectionIn RO
    StrCpy $1 0
    ${IsSelected} ${SectionDesktop} $0
    ${If} $0 = 0
        ${If} ${FileExists} "$DESKTOP\Mixdio.lnk"
            Delete "$DESKTOP\Mixdio.lnk"
            StrCpy $1 1
        ${EndIf}
    ${EndIf}
    ${IsSelected} ${SectionFiles} $0
    ${If} $0 = 0
        ReadRegStr $2 HKCU "${CAPABILITIES}" "ApplicationName"
        ReadRegStr $3 HKCU "Software\RegisteredApplications" "Mixdio"
        ReadRegStr $4 HKCU "${CLASSES}\Mixdio.Audio" ""
        ${If} $2 != ""
        ${OrIf} $3 != ""
        ${OrIf} $4 != ""
            !insertmacro WithdrawFiles
            StrCpy $1 1
        ${EndIf}
    ${EndIf}
    ${IsSelected} ${SectionFolders} $0
    ${If} $0 = 0
        ReadRegStr $2 HKCU "${CLASSES}\Directory\shell\Mixdio" ""
        ReadRegStr $3 HKCU "${CLASSES}\Directory\shell\Mixdio\command" ""
        ${If} $2 != ""
        ${OrIf} $3 != ""
            DeleteRegKey HKCU "${CLASSES}\Directory\shell\Mixdio"
            StrCpy $1 1
        ${EndIf}
    ${EndIf}
    ${If} $1 = 1
        !insertmacro TellExplorer
    ${EndIf}
SectionEnd

; After the sections, because only then their names are known.
Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "Mixdio requires 64-bit Windows." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
    SetRegView 64
    SetShellVarContext current
    ${IfNot} ${AtLeastWin10}
        MessageBox MB_OK|MB_ICONSTOP "Mixdio requires Windows 10 version 1903 or newer." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
    ReadRegStr $0 HKLM "Software\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
    IntCmp $0 18362 supported unsupported supported
    unsupported:
        MessageBox MB_OK|MB_ICONSTOP "Mixdio requires Windows 10 version 1903 or newer." /SD IDOK
        SetErrorLevel 1
        Abort
    supported:
    ReadRegStr $Earlier HKCU "${EARLIER_KEY}" "InstallLocation"
    ${IfNot} ${FileExists} "$Earlier\Uninstall.exe"
        StrCpy $Earlier ""
        !insertmacro UnselectSection ${SectionEarlier}
    ${EndIf}
    ; An update keeps what was chosen the last time.
    ReadRegStr $Installed HKCU "${UNINSTALL_KEY}" "DisplayVersion"
    ${If} $Installed != ""
        ${IfNot} ${FileExists} "$DESKTOP\Mixdio.lnk"
            !insertmacro UnselectSection ${SectionDesktop}
        ${EndIf}
        ReadRegStr $0 HKCU "${CAPABILITIES}" "ApplicationName"
        ${If} $0 == ""
            !insertmacro UnselectSection ${SectionFiles}
        ${EndIf}
        ReadRegStr $0 HKCU "${CLASSES}\Directory\shell\Mixdio" ""
        ${If} $0 != ""
            !insertmacro SelectSection ${SectionFolders}
        ${EndIf}
    ${ElseIf} $Earlier != ""
        ; First install alongside Tremors Music: carry over its choices.
        ${IfNot} ${FileExists} "$DESKTOP\Tremors Music.lnk"
            !insertmacro UnselectSection ${SectionDesktop}
        ${EndIf}
        ReadRegStr $0 HKCU "Software\Tremors\Tremors Music\Capabilities" "ApplicationName"
        ${If} $0 == ""
            ReadRegStr $0 HKCU "Software\Tremors\TremorsMusic\Capabilities" "ApplicationName"
        ${EndIf}
        ${If} $0 == ""
            ReadRegStr $0 HKCU "Software\RegisteredApplications" "Tremors Music"
        ${EndIf}
        ${If} $0 == ""
            ReadRegStr $0 HKCU "Software\RegisteredApplications" "TremorsMusic"
        ${EndIf}
        ${If} $0 == ""
            ReadRegStr $0 HKCU "${CLASSES}\Applications\tremors-music.exe" "FriendlyAppName"
        ${EndIf}
        ${If} $0 == ""
            !insertmacro UnselectSection ${SectionFiles}
        ${EndIf}
        ReadRegStr $0 HKCU "${CLASSES}\Directory\shell\TremorsMusic" ""
        ${If} $0 == ""
            ReadRegStr $0 HKCU "${CLASSES}\Directory\shell\Tremors Music" ""
        ${EndIf}
        ${If} $0 != ""
            !insertmacro SelectSection ${SectionFolders}
        ${EndIf}
        ${If} $INSTDIR == "$LOCALAPPDATA\Programs\Mixdio"
            StrCpy $1 $Earlier
            StrCpy $2 $1 1 -1
            ${If} $2 == "\"
                StrCpy $1 $1 -1
            ${EndIf}
            StrCpy $2 $1 "" -14
            ${If} $2 == "\Tremors Music"
                StrCpy $1 $1 -14
                StrCpy $INSTDIR "$1\Mixdio"
            ${Else}
                StrCpy $2 $1 "" -13
                ${If} $2 == "\TremorsMusic"
                    StrCpy $1 $1 -13
                    StrCpy $INSTDIR "$1\Mixdio"
                ${ElseIf} $1 != ""
                    StrCpy $INSTDIR "$1"
                ${EndIf}
            ${EndIf}
        ${EndIf}
    ${EndIf}
FunctionEnd

; The window is as tall as its options need.
Function .onGUIInit
    StrCpy $Height 412
    ${If} $Earlier != ""
        IntOp $Height $Height + ${ROW}
    ${EndIf}
    Call Dress
FunctionEnd

Function OptionsPage
    Call StartPage
    ${Say} 132 36 348 38 $TitleFont ${FOREGROUND} "Mixdio"
    StrCpy $R9 "Version ${APP_VERSION}, for your Windows account"
    StrCpy $R8 "Install"
    ${If} $Installed == "${APP_VERSION}"
        StrCpy $R9 "Version ${APP_VERSION} is installed. This installs it again."
        StrCpy $R8 "Install again"
    ${ElseIf} $Installed != ""
        StrCpy $R9 "Updates version $Installed to ${APP_VERSION}"
        StrCpy $R8 "Update"
    ${EndIf}
    ${Say} 133 76 347 20 $TextFont ${MUTED} "$R9"

    ${If} $Earlier != ""
        ${Option} "Replace Tremors Music" "Removes the app under its old name. Your library moves to Mixdio." 1 OptionChanged SwitchClicked
        StrCpy $EarlierBox $0
    ${EndIf}
    ${IsSelected} ${SectionDesktop} $R7
    ${Option} "Desktop shortcut" "Next to the entry in the Start menu" $R7 OptionChanged SwitchClicked
    StrCpy $DesktopBox $0
    ${IsSelected} ${SectionFiles} $R7
    ${Option} "Open music files" "Offers Mixdio under Open with. Your usual player stays the same." $R7 OptionChanged SwitchClicked
    StrCpy $FilesBox $0
    ${IsSelected} ${SectionFolders} $R7
    ${Option} "Play folders" "Adds Play with Mixdio to the menu of every folder" $R7 OptionChanged SwitchClicked
    StrCpy $FoldersBox $0

    IntOp $R6 $Row + 14
    ${Say} ${MARGIN} $R6 60 18 $SmallFont ${MUTED} "Install in"
    ${Say} 108 $R6 312 18 $SmallFont ${FOREGROUND} "$INSTDIR"
    StrCpy $FolderText $0
    ${NSD_AddStyle} $0 ${PATH_ELLIPSIS}
    ${Put} Link 432 $R6 48 18 "Change"
    SendMessage $0 ${WM_SETFONT} $SmallFont 0
    SetCtlColors $0 ${ACCENT_HOVER} ${BACKGROUND}
    ${NSD_OnClick} $0 ChangeFolder

    IntOp $R6 $Height - 54
    ${Put} Link ${MARGIN} $R6 200 18 "Free software. Read the license"
    SendMessage $0 ${WM_SETFONT} $SmallFont 0
    SetCtlColors $0 ${MUTED} ${BACKGROUND}
    ${NSD_OnClick} $0 ShowLicense

    Push $R8
    Call PutButton
    nsDialogs::Show
FunctionEnd

Function ChangeFolder
    Pop $0
    nsDialogs::SelectFolderDialog "Install Mixdio in" "$INSTDIR"
    Pop $0
    ${If} $0 == error
        Return
    ${EndIf}
    ; Never spread over a folder that holds other things.
    StrCpy $1 $0 "" -7
    ${If} $1 != "\Mixdio"
        StrCpy $1 $0 1 -1
        ${If} $1 == "\"
            StrCpy $0 $0 -1
        ${EndIf}
        StrCpy $0 "$0\Mixdio"
    ${EndIf}
    StrCpy $INSTDIR $0
    ${NSD_SetText} $FolderText $INSTDIR
FunctionEnd

Function ShowLicense
    Pop $0
    File "/oname=$PLUGINSDIR\License.txt" "${PAYLOAD_DIR}/LICENSE.md"
    Exec 'notepad.exe "$PLUGINSDIR\License.txt"'
FunctionEnd

!macro Choose SECTION BOX
    ${NSD_GetState} ${BOX} $0
    ${If} $0 = ${BST_CHECKED}
        !insertmacro SelectSection ${SECTION}
    ${Else}
        !insertmacro UnselectSection ${SECTION}
    ${EndIf}
!macroend

Function OptionsDone
    ; Where this ends early, the page stays.
    Call WaitUntilClosed
    ${If} $Earlier != ""
        !insertmacro Choose ${SectionEarlier} $EarlierBox
        ${If} $0 = ${BST_CHECKED}
            Call WaitUntilEarlierClosed
        ${EndIf}
    ${EndIf}
    !insertmacro Choose ${SectionDesktop} $DesktopBox
    !insertmacro Choose ${SectionFiles} $FilesBox
    !insertmacro Choose ${SectionFolders} $FoldersBox
    SetErrorLevel 0
    Call EndPage
FunctionEnd

Function WaitUntilEarlierClosed
    retry:
        IfFileExists "$Earlier\tremors-music.exe" 0 closed
        ClearErrors
        FileOpen $0 "$Earlier\tremors-music.exe" a
        IfErrors running
        FileClose $0
        Return
    running:
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Tremors Music is still running. Close it, then try again." /SD IDCANCEL IDRETRY retry
        SetErrorLevel 1
        Abort "Tremors Music is still running."
    closed:
FunctionEnd

Function ProgressShown
    Push "Installing Mixdio"
    Call ShowProgress
FunctionEnd

Function ReadyPage
    Call StartPage
    ${Say} 132 36 348 38 $TitleFont ${FOREGROUND} "Mixdio is ready"
    ${Say} 133 76 347 20 $TextFont ${MUTED} "Find it in the Start menu any time."
    SectionGetFlags ${SectionEarlier} $0
    IntOp $0 $0 & ${SF_SELECTED}
    ${If} $0 <> 0
        ${Say} ${MARGIN} 140 440 40 $TextFont ${FOREGROUND} "Your library from Tremors Music, with its playlists and favorites, will be there when you open it."
    ${ElseIf} $Installed == ""
        ${Say} ${MARGIN} 140 440 40 $TextFont ${FOREGROUND} "Open it and add the folder with your music."
    ${EndIf}
    IntOp $R6 $Height - 54
    ${Put} Link ${MARGIN} $R6 60 18 "Close"
    SendMessage $0 ${WM_SETFONT} $SmallFont 0
    SetCtlColors $0 ${MUTED} ${BACKGROUND}
    ${NSD_OnClick} $0 CloseOnly
    StrCpy $OpenApp 1
    Push "Open Mixdio"
    Call PutButton
    nsDialogs::Show
FunctionEnd

Function CloseOnly
    Pop $0
    StrCpy $OpenApp 0
    SendMessage $HWNDPARENT ${NEXT_PAGE} 1 0
FunctionEnd

Function ReadyDone
    Call EndPage
    ${If} $OpenApp = 1
        Exec '"$INSTDIR\mixdio.exe"'
    ${EndIf}
FunctionEnd

Var RemoveData
Var DataBox

Function un.onInit
    StrCpy $RemoveData 0
    SetRegView 64
    SetShellVarContext current
FunctionEnd

Function un.onGUIInit
    StrCpy $Height 280
    Call un.Dress
FunctionEnd

Function un.AskPage
    Call un.StartPage
    ${Say} 132 36 348 38 $TitleFont ${FOREGROUND} "Remove Mixdio?"
    ${Say} 133 76 347 20 $TextFont ${MUTED} "Your music files stay where they are."
    ${Option} "Forget my library too" "Playlists, favorites, play history, artwork, and settings" 0 un.OptionChanged un.SwitchClicked
    StrCpy $DataBox $0
    Push "Remove"
    Call un.PutButton
    nsDialogs::Show
FunctionEnd

Function un.AskDone
    Call un.WaitUntilClosed
    ${NSD_GetState} $DataBox $RemoveData
    SetErrorLevel 0
    Call un.EndPage
FunctionEnd

Function un.ProgressShown
    Push "Removing Mixdio"
    Call un.ShowProgress
FunctionEnd

Function un.GonePage
    Call un.StartPage
    ${Say} 132 36 348 38 $TitleFont ${FOREGROUND} "Mixdio is removed"
    ${If} $RemoveData = ${BST_CHECKED}
        ${Say} 133 76 347 20 $TextFont ${MUTED} "Its library was removed too."
    ${Else}
        ${Say} 133 76 347 20 $TextFont ${MUTED} "Your library is kept."
    ${EndIf}
    Push "Close"
    Call un.PutButton
    nsDialogs::Show
FunctionEnd

Section "Uninstall"
    Call un.WaitUntilClosed
    Delete "$DESKTOP\Mixdio.lnk"
    Delete "$SMPROGRAMS\Mixdio\Mixdio.lnk"
    Delete "$SMPROGRAMS\Mixdio\Uninstall Mixdio.lnk"
    RMDir "$SMPROGRAMS\Mixdio"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    !insertmacro WithdrawFiles
    DeleteRegKey HKCU "${CLASSES}\Directory\shell\Mixdio"
    !insertmacro TellExplorer
    Delete "$INSTDIR\mixdio.exe"
    Delete "$INSTDIR\LICENSE.md"
    Delete "$INSTDIR\SOURCE.txt"
    Delete "$INSTDIR\NSIS-LICENSES.txt"
    Delete "$INSTDIR\THIRD-PARTY.txt"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    ${If} $RemoveData = ${BST_CHECKED}
        RMDir /r "$LOCALAPPDATA\Tremors\Mixdio"
        RMDir "$LOCALAPPDATA\Tremors"
    ${EndIf}
SectionEnd
