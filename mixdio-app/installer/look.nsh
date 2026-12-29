; SPDX-License-Identifier: GPL-3.0-only
; Copyright (C) 2026 Tremors and contributors
;
; Makes the installer and the uninstaller look like the app: one dark window, the app's font, and
; its buttons and switches. Pictures lie over real Windows controls, which keep doing the work, so
; that Tab, Space, Enter, Escape, and screen readers go on as usual.

!include "nsDialogs.nsh"
!include "WinMessages.nsh"

!define BACKGROUND 0F0F12
!define FOREGROUND F5F5F7
!define MUTED 90909E
!define LINE_COLOR 26262F
!define ACCENT FA2D48
!define ACCENT_HOVER FB4A61
; The same background as Windows writes colors, with blue first.
!define BACKGROUND_BGR 0x120F0F
!define FOREGROUND_BGR 0xF7F5F5
!define ACCENT_BGR 0x482DFA
!define TRACK_BGR 0x473B3B

!define WIDTH 520
!define MARGIN 40
!define ROW 52

!define LOAD_FROM_FILE 0x10
!define PRIVATE_FONT 0x10
!define NOTHING_ELSE_MOVES 0x14 ; No activation, no change of the order.
!define LEFT_TEXT 0x20
!define CENTERED 0x201 ; In both directions.
!define PATH_ELLIPSIS 0x8000
!define NEXT_PAGE 0x408
!define SW_SHOWNA 8

XPStyle on
BrandingText " "
ShowInstDetails nevershow
ShowUninstDetails nevershow

Var Scale ; Of the display, in percent
Var Sharpness ; The size of pictures that fits it best
Var Height
Var Dialog
Var TitleFont
Var StrongFont
Var TextFont
Var SmallFont
Var Logo
Var ButtonPicture
Var ButtonText
Var ButtonFocus
Var ButtonFace
Var ButtonFaceHover
Var Hovered
Var Focused
Var SwitchOn
Var SwitchOff
Var Row

; Pixels for a length at the usual scale.
!macro Px OUT LENGTH
    IntOp ${OUT} ${LENGTH} * $Scale
    IntOp ${OUT} ${OUT} / 100
!macroend
!define Px "!insertmacro Px"

; A control at a place of the page. Leaves its handle in $0.
!macro Put KIND X Y W H TEXT
    ${Px} $R1 ${X}
    ${Px} $R2 ${Y}
    ${Px} $R3 ${W}
    ${Px} $R4 ${H}
    ${NSD_Create${KIND}} $R1 $R2 $R3 $R4 "${TEXT}"
    Pop $0
!macroend
!define Put "!insertmacro Put"

!macro Say X Y W H FONT COLOR TEXT
    ${Put} Label ${X} ${Y} ${W} ${H} "${TEXT}"
    SendMessage $0 ${WM_SETFONT} ${FONT} 0
    SetCtlColors $0 ${COLOR} ${BACKGROUND}
!macroend
!define Say "!insertmacro Say"

!macro Hairline Y
    ${Px} $R1 ${MARGIN}
    ${Px} $R2 ${Y}
    ${Px} $R3 440
    ${NSD_CreateLabel} $R1 $R2 $R3 1 ""
    Pop $0
    SetCtlColors $0 "" ${LINE_COLOR}
!macroend
!define Hairline "!insertmacro Hairline"

; Something to turn on or off. Leaves the check box in $0, and Row at the next free place.
!macro Option TITLE DESCRIPTION CHOSEN CHANGED CLICKED
    IntOp $R5 $Row + 15
    ${Put} Bitmap 440 $R5 40 22 ""
    StrCpy $2 $0
    ; The box reaches a little higher than the switch.
    IntOp $R5 $Row + 5
    ${Px} $R1 440
    ${Px} $R2 $R5
    ${Px} $R3 40
    ${Px} $R4 10
    ; Not a label of the usual kind, which others may paint over.
    nsDialogs::CreateControl STATIC ${DEFAULT_STYLES} 0 $R1 $R2 $R3 $R4 ""
    Pop $0
    SetCtlColors $0 "" ${BACKGROUND}
    IntOp $R5 $Row + 6
    ${Put} CheckBox ${MARGIN} $R5 440 20 "${TITLE}"
    ; Without its theme, it takes on our colors. The picture covers its box.
    System::Call 'uxtheme::SetWindowTheme(p r0, w " ", w " ")'
    ${NSD_AddStyle} $0 ${LEFT_TEXT}
    SendMessage $0 ${WM_SETFONT} $StrongFont 0
    SetCtlColors $0 ${FOREGROUND} ${BACKGROUND}
    nsDialogs::SetUserData $0 $2
    nsDialogs::SetUserData $2 $0
    ${NSD_OnClick} $0 ${CHANGED}
    ${NSD_OnClick} $2 ${CLICKED}
    ${If} ${CHOSEN} <> 0
        ${NSD_Check} $0
        SendMessage $2 ${STM_SETIMAGE} 0 $SwitchOn
    ${Else}
        SendMessage $2 ${STM_SETIMAGE} 0 $SwitchOff
    ${EndIf}
    Push $0
    IntOp $R5 $Row + 27
    ${Say} ${MARGIN} $R5 380 17 $SmallFont ${MUTED} "${DESCRIPTION}"
    IntOp $Row $Row + ${ROW}
    IntOp $R5 $Row - 1
    ${Hairline} $R5
    Pop $0
!macroend
!define Option "!insertmacro Option"

!macro Picture OUT NAME W H
    ${Px} $R3 ${W}
    ${Px} $R4 ${H}
    System::Call 'user32::LoadImage(p 0, t "$PLUGINSDIR\${NAME}-$Sharpness.bmp", i ${IMAGE_BITMAP}, i R3, i R4, i ${LOAD_FROM_FILE}) p .s'
    Pop ${OUT}
!macroend
!define Picture "!insertmacro Picture"

!macro BringPicture NAME SCALE
    File "/oname=${NAME}-${SCALE}.bmp" "${ART}/${NAME}-${SCALE}.bmp"
!macroend

!macro HidePart ID
    GetDlgItem $0 $HWNDPARENT ${ID}
    ShowWindow $0 ${SW_HIDE}
!macroend

!macro PutAside ID
    GetDlgItem $0 $HWNDPARENT ${ID}
    System::Call 'user32::SetWindowPos(p r0, p 0, i -900, i 0, i 90, i 25, i ${NOTHING_ELSE_MOVES})'
!macroend

; Keep Cancel available for Escape without trapping Tab focus on an offscreen control.
!macro PutAsideNoTab ID
    GetDlgItem $0 $HWNDPARENT ${ID}
    System::Call 'user32::GetWindowLong(p r0, i -16) i .r1'
    IntOp $1 $1 & 0xFFFEFFFF
    System::Call 'user32::SetWindowLong(p r0, i -16, i r1)'
    System::Call 'user32::SetWindowPos(p r0, p 0, i -900, i 0, i 90, i 25, i ${NOTHING_ELSE_MOVES})'
!macroend

!macro HideProgressPart ID
    GetDlgItem $0 $Dialog ${ID}
    ShowWindow $0 ${SW_HIDE}
!macroend

!macro BringPictures SCALE
    !insertmacro BringPicture "logo" ${SCALE}
    !insertmacro BringPicture "button" ${SCALE}
    !insertmacro BringPicture "button-hover" ${SCALE}
    !insertmacro BringPicture "on" ${SCALE}
    !insertmacro BringPicture "off" ${SCALE}
!macroend

; Puts 1 into OUT for a section that is chosen, and 0 for others.
!macro IsSelected SECTION OUT
    SectionGetFlags ${SECTION} ${OUT}
    IntOp ${OUT} ${OUT} & 1
!macroend
!define IsSelected "!insertmacro IsSelected"

!macro Look PREFIX
Function ${PREFIX}UnpackLook
    InitPluginsDir
    Push $OUTDIR
    SetOutPath $PLUGINSDIR
    File "${ART}/Manrope-Regular.ttf"
    File "${ART}/Manrope-Bold.ttf"
    ${If} $Sharpness = 100
        !insertmacro BringPictures 100
    ${ElseIf} $Sharpness = 125
        !insertmacro BringPictures 125
    ${ElseIf} $Sharpness = 150
        !insertmacro BringPictures 150
    ${Else}
        !insertmacro BringPictures 200
    ${EndIf}
    Pop $OUTDIR
FunctionEnd

; Before the first page: prepare the window. Height is how tall its inside should be.
Function ${PREFIX}Dress
    System::Call 'user32::GetDC(p 0) p .r0'
    System::Call 'gdi32::GetDeviceCaps(p r0, i 88) i .r1'
    System::Call 'user32::ReleaseDC(p 0, p r0)'
    IntOp $Scale $1 * 100
    IntOp $Scale $Scale / 96
    ${If} $Scale <= 100
        StrCpy $Sharpness 100
    ${ElseIf} $Scale <= 125
        StrCpy $Sharpness 125
    ${ElseIf} $Scale <= 150
        StrCpy $Sharpness 150
    ${Else}
        StrCpy $Sharpness 200
    ${EndIf}
    Call ${PREFIX}UnpackLook

    System::Call 'gdi32::AddFontResourceEx(t "$PLUGINSDIR\Manrope-Regular.ttf", i ${PRIVATE_FONT}, p 0)'
    System::Call 'gdi32::AddFontResourceEx(t "$PLUGINSDIR\Manrope-Bold.ttf", i ${PRIVATE_FONT}, p 0)'
    CreateFont $TitleFont "Manrope" 20 700
    CreateFont $StrongFont "Manrope" 10 700
    CreateFont $TextFont "Manrope" 10 400
    CreateFont $SmallFont "Manrope" 8 400
    ${Picture} $Logo "logo" 72 72
    ${Picture} $ButtonFace "button" 152 40
    ${Picture} $ButtonFaceHover "button-hover" 152 40
    ${Picture} $SwitchOn "on" 40 22
    ${Picture} $SwitchOff "off" 40 22

    ; A dark title bar, where Windows knows how: first any dark one, then one in our color.
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i ${BACKGROUND_BGR}, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i ${FOREGROUND_BGR}, i 4)'
    SetCtlColors $HWNDPARENT "" ${BACKGROUND}

    ; The parts of the usual wizard give way to the page.
    !insertmacro HidePart 1028
    !insertmacro HidePart 1034
    !insertmacro HidePart 1035
    !insertmacro HidePart 1036
    !insertmacro HidePart 1037
    !insertmacro HidePart 1038
    !insertmacro HidePart 1039
    !insertmacro HidePart 1045
    !insertmacro HidePart 1256
    ; Next stays for Enter, Tab, and screen readers; Cancel stays for Escape without taking Tab; Back is unused.
    !insertmacro PutAside 1
    !insertmacro PutAsideNoTab 2
    !insertmacro HidePart 3

    ${Px} $R3 ${WIDTH}
    ${Px} $R4 $Height
    GetDlgItem $0 $HWNDPARENT 1018
    System::Call 'user32::SetWindowPos(p r0, p 0, i 0, i 0, i R3, i R4, i ${NOTHING_ELSE_MOVES})'
    ; The frame comes on top of the inside.
    System::Call 'user32::GetWindowRect(p $HWNDPARENT, @ r1)'
    System::Call '*$1(i .r2, i .r3, i .r4, i .r5)'
    IntOp $4 $4 - $2
    IntOp $5 $5 - $3
    System::Call 'user32::GetClientRect(p $HWNDPARENT, @ r1)'
    System::Call '*$1(i, i, i .r6, i .r7)'
    IntOp $4 $4 - $6
    IntOp $4 $4 + $R3
    IntOp $5 $5 - $7
    IntOp $5 $5 + $R4
    ; In the middle of the space that the task bar leaves.
    System::Call 'user32::SystemParametersInfo(i 48, i 0, @ r1, i 0)'
    System::Call '*$1(i .r2, i .r3, i .r6, i .r7)'
    IntOp $6 $6 + $2
    IntOp $6 $6 - $4
    IntOp $6 $6 / 2
    IntOp $7 $7 + $3
    IntOp $7 $7 - $5
    IntOp $7 $7 / 2
    System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r6, i r7, i r4, i r5, i ${NOTHING_ELSE_MOVES})'
FunctionEnd

; An empty page with the logo.
Function ${PREFIX}StartPage
    nsDialogs::Create 1018
    Pop $Dialog
    SetCtlColors $Dialog "" ${BACKGROUND}
    ${Put} Bitmap ${MARGIN} 32 72 72 ""
    SendMessage $0 ${STM_SETIMAGE} 0 $Logo
    StrCpy $Row 124
FunctionEnd

; The one thing that a page is about: the button at the bottom right, which also Enter presses.
Function ${PREFIX}PutButton
    Exch $R0
    IntOp $R5 $Height - 58
    ; What comes first lies on top.
    ${Put} Label 348 $R5 112 26 "$R0"
    StrCpy $ButtonText $0
    ${NSD_AddStyle} $0 ${CENTERED}
    SendMessage $0 ${WM_SETFONT} $StrongFont 0
    SetCtlColors $0 FFFFFF ${ACCENT}
    ${NSD_OnClick} $0 ${PREFIX}ButtonClicked
    IntOp $R5 $Height - 30
    ${Px} $R1 356
    ${Px} $R2 $R5
    ${Px} $R3 96
    ${NSD_CreateLabel} $R1 $R2 $R3 2 ""
    Pop $ButtonFocus
    SetCtlColors $ButtonFocus "" FFFFFF
    ${NSD_OnClick} $ButtonFocus ${PREFIX}ButtonClicked
    ShowWindow $ButtonFocus ${SW_HIDE}
    IntOp $R5 $Height - 65
    ${Put} Bitmap 328 $R5 152 40 ""
    StrCpy $ButtonPicture $0
    SendMessage $0 ${STM_SETIMAGE} 0 $ButtonFace
    ${NSD_OnClick} $0 ${PREFIX}ButtonClicked
    StrCpy $Hovered 0
    StrCpy $Focused 0
    ${NSD_CreateTimer} ${PREFIX}Hover 40
    GetDlgItem $0 $HWNDPARENT 1
    SendMessage $0 ${WM_SETTEXT} 0 "STR:$R0"
    SendMessage $HWNDPARENT ${WM_NEXTDLGCTL} $0 1
    Pop $R0
FunctionEnd

Function ${PREFIX}ButtonClicked
    Pop $0
    SendMessage $HWNDPARENT ${NEXT_PAGE} 1 0
FunctionEnd

; Light up the button under the pointer or when focused by the keyboard.
Function ${PREFIX}Hover
    System::Call 'user32::GetCursorPos(@ r1)'
    System::Call '*$1(l .r2)'
    System::Call 'user32::WindowFromPoint(l r2) p .r0'
    StrCpy $1 0
    ${If} $0 = $ButtonPicture
    ${OrIf} $0 = $ButtonText
    ${OrIf} $0 = $ButtonFocus
        StrCpy $1 1
    ${EndIf}
    GetDlgItem $2 $HWNDPARENT 1
    System::Call 'user32::GetFocus() p .r3'
    StrCpy $4 0
    ${If} $3 = $2
        StrCpy $4 1
    ${EndIf}
    IntOp $5 $1 | $4
    ${If} $5 = $Hovered
    ${AndIf} $4 = $Focused
        Return
    ${EndIf}
    ${If} $5 <> $Hovered
        StrCpy $Hovered $5
        ${If} $5 = 1
            SendMessage $ButtonPicture ${STM_SETIMAGE} 0 $ButtonFaceHover
            SetCtlColors $ButtonText FFFFFF ${ACCENT_HOVER}
        ${Else}
            SendMessage $ButtonPicture ${STM_SETIMAGE} 0 $ButtonFace
            SetCtlColors $ButtonText FFFFFF ${ACCENT}
        ${EndIf}
        System::Call 'user32::InvalidateRect(p $ButtonText, p 0, i 1)'
    ${EndIf}
    ${If} $4 <> $Focused
        StrCpy $Focused $4
        ${If} $4 = 1
            ShowWindow $ButtonFocus ${SW_SHOWNA}
            System::Call 'user32::InvalidateRect(p $ButtonFocus, p 0, i 1)'
        ${Else}
            ShowWindow $ButtonFocus ${SW_HIDE}
            System::Call 'user32::InvalidateRect(p $ButtonPicture, p 0, i 1)'
            System::Call 'user32::InvalidateRect(p $ButtonText, p 0, i 1)'
        ${EndIf}
    ${EndIf}
FunctionEnd

Function ${PREFIX}EndPage
    ${NSD_KillTimer} ${PREFIX}Hover
FunctionEnd

; A check box changed: its switch follows.
Function ${PREFIX}OptionChanged
    Pop $0
    nsDialogs::GetUserData $0
    Pop $1
    ${NSD_GetState} $0 $2
    ${If} $2 = ${BST_CHECKED}
        SendMessage $1 ${STM_SETIMAGE} 0 $SwitchOn
    ${Else}
        SendMessage $1 ${STM_SETIMAGE} 0 $SwitchOff
    ${EndIf}
FunctionEnd

Function ${PREFIX}SwitchClicked
    Pop $0
    nsDialogs::GetUserData $0
    Pop $1
    SendMessage $1 ${BM_CLICK} 0 0
FunctionEnd

; The page that shows the work. Its text is on the stack.
Function ${PREFIX}ShowProgress
    Exch $R0
    FindWindow $Dialog "#32770" "" $HWNDPARENT
    ${Px} $R3 ${WIDTH}
    ${Px} $R4 $Height
    System::Call 'user32::SetWindowPos(p $Dialog, p 0, i 0, i 0, i R3, i R4, i ${NOTHING_ELSE_MOVES})'
    SetCtlColors $Dialog "" ${BACKGROUND}
    ; The icon has no number of its own.
    StrCpy $1 0
    ${Do}
        FindWindow $1 "Static" "" $Dialog $1
        System::Call 'user32::GetDlgCtrlID(p r1) i .r0'
        ${If} $1 <> 0
        ${AndIf} $0 <> 1006
            ShowWindow $1 ${SW_HIDE}
        ${EndIf}
    ${LoopUntil} $1 = 0
    !insertmacro HideProgressPart 1016
    !insertmacro HideProgressPart 1027

    ; This page is not one of nsDialogs, so the logo is made by hand.
    ${Px} $R1 ${MARGIN}
    ${Px} $R2 32
    ${Px} $R3 72
    System::Call 'user32::CreateWindowEx(i 0, t "STATIC", t "", i 0x5000000E, i R1, i R2, i R3, i R3, p $Dialog, p 0, p 0, p 0) p .r0'
    SendMessage $0 ${STM_SETIMAGE} 0 $Logo

    ${Px} $R1 132
    ${Px} $R2 50
    ${Px} $R3 348
    ${Px} $R4 38
    GetDlgItem $0 $Dialog 1006
    System::Call 'user32::SetWindowPos(p r0, p 0, i R1, i R2, i R3, i R4, i ${NOTHING_ELSE_MOVES})'
    SendMessage $0 ${WM_SETFONT} $TitleFont 0
    SetCtlColors $0 ${FOREGROUND} ${BACKGROUND}
    SetDetailsPrint textonly
    DetailPrint $R0
    ; Files pass by too fast to be read.
    SetDetailsPrint none
    SetAutoClose true

    GetDlgItem $0 $Dialog 1004
    System::Call 'uxtheme::SetWindowTheme(p r0, w " ", w " ")'
    System::Call 'user32::SetWindowLong(p r0, i -20, i 0)' ; Without a sunken edge
    System::Call 'user32::SetWindowLong(p r0, i -16, i 0x50000001)' ; Smooth instead of blocks
    ${Px} $R1 ${MARGIN}
    ${Px} $R2 140
    ${Px} $R3 440
    ${Px} $R4 6
    System::Call 'user32::SetWindowPos(p r0, p 0, i R1, i R2, i R3, i R4, i 0x34)'
    SendMessage $0 0x409 0 ${ACCENT_BGR}
    SendMessage $0 0x2001 0 ${TRACK_BGR}
    Pop $R0
FunctionEnd
!macroend
