; icon2rom.asm - a replacement boot ROM for the emulated ICON2.
;
; Copyright (c) 2026 Dani Sarfati. MIT License (see LICENSE at the top of
; the repository). Written from scratch for icon-emu from the interface
; documented in docs/icon2_hardware.md and docs/nvram_rtc_disk_install.md;
; it contains no code or data from a Unisys ROM.
;
; Assemble: nasm -f bin -o icon2rom.bin icon2rom.asm   (the image is committed)
;
; The 32 KB image sits at F8000-FFFFF; this code runs with CS = F800.
; What it does:
;   1. moves the 80186 peripheral control block to F600 and masks interrupts;
;   2. reads its settings from the 32-word NVRAM image at ROM 7F60 (the
;      emulator fills it in; layout in icon2nv.rs): w10 = own node (high) /
;      boot server (low), w12 bits 0-4 = boot type;
;   3. netboots over the COM9026 with the ICON protocol: a request
;      FF FF 00 03 n 00 's' 'e' 'g' type to the server, then broadcast
;      replies FF..FF 'b' 'b' type, block, last, seg, off, count, entry IP,
;      entry CS, BX, ES, 0, data (the data at reply +29);
;   4. jumps to the entry with ES:BX from the reply and AX = node:server.
; It also provides the ROM data table at F000:FFE2 and an int 5Ch handler
; for the low functions the ICON2 kernel passes to the ROM.

        cpu 186
        org 0

; ---- Hardware
PCB_RELREG  equ 0FFFEh          ; relocation register before the move
PCB_MASK    equ 0F628h          ; interrupt mask register after it
NET_NODE    equ 0F7ECh
NET_STATUS  equ 0F7EEh
NET_COMMAND equ 0F7EFh
NET_CONTROL equ 0F7F8h
NET_RAM_SEG equ 0F780h          ; packet RAM: page n at n * 200h

ST_RI       equ 80h
ST_TA       equ 01h

; ---- Working storage (segment 9000, away from everything a kernel loads)
WORK_SEG    equ 9000h
v_node      equ 0
v_server    equ 1
v_type      equ 2
v_attempt   equ 3
v_last      equ 4               ; last block, FFFFh until seen
v_entry     equ 6               ; IP, CS, BX, ES
v_bitmap    equ 10h             ; one bit per block, 1024 blocks
v_tries     equ 0A0h            ; requests no server has answered
v_got       equ 0A1h            ; 1 once any reply came
v_loaders   equ 0A2h            ; loaders disabled: bit 0 network, 1 diskette, 2 hard disk
v_spc       equ 0A4h            ; the hard disk's geometry, from its drive record
v_spt       equ 0A6h
v_first     equ 0A8h
v_ss        equ 0AAh            ; the ROM's stack while a disk loader runs
v_sp        equ 0ACh

; ---- The Disk card's AT hard disk (the task file at 1F0)
AT_DATA     equ 1F0h
AT_COUNT    equ 1F2h
AT_SEC      equ 1F3h
AT_CYLLO    equ 1F4h
AT_CYLHI    equ 1F5h
AT_SDH      equ 1F6h
AT_CMD      equ 1F7h
LOADER_SEG  equ 7000h           ; where a disk loader runs, as the ICON ROM puts it

; ---- ROM layout
INT5C_AT    equ 7000h           ; paragraph-aligned: F000:F000 = FF00:0000
TABLE_T     equ 0FF40h          ; T, the value at F000:FFE2 (ROM 7F40)
NVRAM_AT    equ 7F60h

start:
        cli
        cld
        mov dx, PCB_RELREG
        mov ax, 20F6h           ; PCB to I/O F600, keep ESC trapping off
        out dx, ax
        mov dx, PCB_MASK
        mov ax, 00FFh           ; every interrupt source masked
        out dx, ax
        mov dx, 0F700h          ; display: mode 0 (640 x 240 x 1), picture on
        mov al, 20h
        out dx, al
        mov ax, WORK_SEG
        mov ss, ax
        mov sp, 0FFFEh
        mov ds, ax
        mov es, ax
        xor di, di
        mov cx, 0B0h
        xor ax, ax
        rep stosb
        mov word [v_last], 0FFFFh

        ; int 5Ch -> the ROM handler, until the kernel installs its own.
        push ds
        xor ax, ax
        mov ds, ax
        mov word [5Ch * 4], 0
        mov word [5Ch * 4 + 2], 0FF00h
        pop ds

        ; Settings from the NVRAM image.
        mov ax, [cs:NVRAM_AT + 10 * 2]
        mov [v_server], al
        mov [v_node], ah
        mov al, [cs:NVRAM_AT + 12 * 2]
        and al, 1Fh
        mov [v_type], al
        mov byte [v_attempt], 5
        ; Which loaders may run (int 5Ch 39h reports the same nibble): w12
        ; bits 8-11, set = disabled: bit 0 network, 1 diskette, 2 hard disk.
        ; The ICON keeps this in w0 bits 12-15, which hold the card on an
        ; ICON2 (icon2nv.rs).
        mov al, [cs:NVRAM_AT + 12 * 2 + 1]
        and al, 0Fh
        mov [v_loaders], al

        ; The COM9026: reset with the node ID latched, then run.
        mov dx, NET_NODE
        mov al, [v_node]
        out dx, al
        mov dx, NET_CONTROL
        xor al, al
        out dx, al
        mov al, 3
        out dx, al
        mov dx, NET_COMMAND
        mov al, 1Eh             ; clear POR and RECON
        out dx, al
        mov al, 01h             ; transmitter off
        out dx, al
        mov al, 02h             ; receiver off
        out dx, al

        mov si, msg_waiting
        test byte [v_loaders], 1
        jz .say
        mov si, msg_disk
.say:   call say
        test byte [v_loaders], 1
        jz request
disk_only:                      ; the network is disabled: the hard disk or nothing
        call disk_boot
.halt:
        hlt
        jmp .halt

request:
        call send_request
        call arm_receive
.wait:
        mov cx, 0               ; about 1 s of polling before asking again
        mov bx, 3
.poll:
        mov dx, NET_STATUS
        in al, dx
        test al, ST_RI
        jnz .got
        loop .poll
        dec bx
        jnz .poll
        inc byte [v_attempt]
        ; No server has answered for about 10 s: try the hard disk, if enabled.
        cmp byte [v_got], 0
        jne request
        inc byte [v_tries]
        cmp byte [v_tries], 10
        jb request
        mov byte [v_tries], 0
        test byte [v_loaders], 4
        jnz request
        call disk_boot          ; returns when it can't boot the disk
        jmp request
.got:
        call take_reply         ; CF = 1 when the whole image is in
        jc boot
        call arm_receive
        jmp .wait

boot:
        mov ah, [v_node]
        mov al, [v_server]
        mov bx, [v_entry + 4]
        mov cx, [v_entry + 6]
        mov es, cx
        xor cx, cx
        jmp far [v_entry]

; ---- What the ROM is doing, in the middle of the screen: a fileserver takes
; half a minute to start, and a black screen looks like a dead machine. Mode
; 0, in the place the kernel's own screen will be, in its console's colours
; (NVRAM words 15 and 16). SI = the text in CS, ending in 0; the texts are 30
; characters, so one covers another. Keeps DS and ES.
SCREEN_SEG  equ 0A530h          ; the palette; the picture is 20h bytes on
TEXT_AT     equ 20h + 116 * 80 + 25
say:
        push es
        mov ax, SCREEN_SEG
        mov es, ax
        mov ax, [cs:NVRAM_AT + 15 * 2]
        mov [es:0], ax
        mov ax, [cs:NVRAM_AT + 16 * 2]
        mov [es:2], ax
        mov dx, 0F708h
        mov ax, SCREEN_SEG
        out dx, ax
        mov di, TEXT_AT
.char:
        mov al, [cs:si]
        inc si
        or al, al
        jz .done
        mov bx, font            ; find its glyph; the first is the space
        mov cx, FONT_CHARS
.find:
        cmp al, [cs:bx]
        je .draw
        add bx, 9
        loop .find
        mov bx, font
.draw:
        push di
        mov cx, 8
.row:
        inc bx
        mov al, [cs:bx]
        stosb
        add di, 79
        loop .row
        pop di
        inc di
        jmp .char
.done:
        pop es
        ret

msg_waiting db 'Waiting for the fileserver... ', 0
msg_loading db 'Loading from the fileserver...', 0
msg_disk    db 'Starting from the hard disk...', 0

; The characters those use, 8 x 8, leftmost pixel in bit 0 as the ICON2 has
; it (from font8x8, public domain).
font:
        db ' ', 000h, 000h, 000h, 000h, 000h, 000h, 000h, 000h
        db '.', 000h, 000h, 000h, 000h, 000h, 00Ch, 00Ch, 000h
        db 'L', 00Fh, 006h, 006h, 006h, 046h, 066h, 07Fh, 000h
        db 'S', 01Eh, 033h, 007h, 00Eh, 038h, 033h, 01Eh, 000h
        db 'W', 063h, 063h, 063h, 06Bh, 07Fh, 077h, 063h, 000h
        db 'a', 000h, 000h, 01Eh, 030h, 03Eh, 033h, 06Eh, 000h
        db 'd', 038h, 030h, 030h, 03Eh, 033h, 033h, 06Eh, 000h
        db 'e', 000h, 000h, 01Eh, 033h, 03Fh, 003h, 01Eh, 000h
        db 'f', 01Ch, 036h, 006h, 00Fh, 006h, 006h, 00Fh, 000h
        db 'g', 000h, 000h, 06Eh, 033h, 033h, 03Eh, 030h, 01Fh
        db 'h', 007h, 006h, 036h, 06Eh, 066h, 066h, 067h, 000h
        db 'i', 00Ch, 000h, 00Eh, 00Ch, 00Ch, 00Ch, 01Eh, 000h
        db 'k', 007h, 006h, 066h, 036h, 01Eh, 036h, 067h, 000h
        db 'l', 00Eh, 00Ch, 00Ch, 00Ch, 00Ch, 00Ch, 01Eh, 000h
        db 'm', 000h, 000h, 033h, 07Fh, 07Fh, 06Bh, 063h, 000h
        db 'n', 000h, 000h, 01Fh, 033h, 033h, 033h, 033h, 000h
        db 'o', 000h, 000h, 01Eh, 033h, 033h, 033h, 01Eh, 000h
        db 'r', 000h, 000h, 03Bh, 06Eh, 066h, 006h, 00Fh, 000h
        db 's', 000h, 000h, 03Eh, 003h, 01Eh, 030h, 01Fh, 000h
        db 't', 008h, 00Ch, 03Eh, 00Ch, 00Ch, 02Ch, 018h, 000h
        db 'v', 000h, 000h, 033h, 033h, 033h, 01Eh, 00Ch, 000h
FONT_CHARS  equ ($ - font) / 9

; ---- Hard-disk boot (the Disk card's AT disk), as the ICON ROM boots its
; WD1002 disk: sector 0 holds the ICON drive record (+10h = 2, 55AA at the
; end); +2 is the loader's first block (1-based) and +4 its length. The
; loader is read to 7000:0000, must start with a near call to a POP AX, and
; is far-called with DS = SS = 7000. atload.asm (MIT) is such a loader.
; Returns if there is no disk, no drive record or no loader, or if the
; loader returns (AX = its error).
disk_boot:
        mov dx, AT_CMD
        in al, dx
        cmp al, 0FFh            ; nothing at 1F7: no AT disk
        je .none
        mov word [v_spc], 1     ; sector 0 = cylinder 0, head 0, sector 1
        mov word [v_spt], 1
        mov word [v_first], 1
        mov ax, LOADER_SEG
        mov es, ax
        xor si, si
        call at_read
        jc .none
        cmp byte [es:10h], 2
        jne .none
        cmp word [es:1FEh], 0AA55h
        jne .none
        mov ax, [es:18h]
        or ax, ax
        jz .none
        mov [v_spc], ax
        mov ax, [es:1Ch]
        or ax, ax
        jz .none
        mov [v_spt], ax
        mov ax, [es:1Eh]
        mov [v_first], ax
        mov si, [es:2]
        or si, si
        jz .none
        dec si                  ; 1-based block -> 0-based sector
        mov cx, [es:4]
        jcxz .none
.load:
        push cx
        call at_read
        pop cx
        jc .none
        mov ax, es
        add ax, 20h
        mov es, ax
        inc si
        loop .load
        mov ax, LOADER_SEG
        mov es, ax
        cmp byte [es:0], 0E8h   ; call
        jne .none
        mov bx, [es:1]
        add bx, 3
        cmp byte [es:bx], 58h   ; pop ax
        jne .none
        mov [v_ss], ss
        mov [v_sp], sp
        mov ax, LOADER_SEG
        cli
        mov ss, ax
        mov sp, 0FFFEh
        mov ds, ax
        push cs                 ; far call 7000:0000
        mov ax, .back
        push ax
        push word LOADER_SEG
        push word 0
        retf
.back:
        mov bx, WORK_SEG
        mov ds, bx
        cli
        mov ss, [v_ss]
        mov sp, [v_sp]
.none:
        mov ax, WORK_SEG
        mov ds, ax
        ret

; Read 0-based sector SI of the AT disk to ES:0000 (geometry in v_spc,
; v_spt, v_first). CF = 1 on error.
at_read:
        push bx
        mov ax, si
        xor dx, dx
        div word [v_spc]        ; AX = cylinder, DX = sector in cylinder
        mov bx, ax
        mov ax, dx
        xor dx, dx
        div word [v_spt]        ; AX = head, DX = sector in track
        add dx, [v_first]
        mov ah, al
        mov al, dl
        mov dx, AT_SEC
        out dx, al
        mov al, bl
        mov dx, AT_CYLLO
        out dx, al
        mov al, bh
        mov dx, AT_CYLHI
        out dx, al
        mov al, ah
        and al, 0Fh
        or al, 0A0h
        mov dx, AT_SDH
        out dx, al
        mov al, 1
        mov dx, AT_COUNT
        out dx, al
        mov al, 20h             ; READ SECTORS
        mov dx, AT_CMD
        out dx, al
        mov cx, 0
.wait:
        in al, dx
        test al, 80h
        jz .ready
        loop .wait
        jmp .err
.ready:
        test al, 01h
        jnz .err
        test al, 08h
        jz .err
        mov dx, AT_DATA
        xor di, di
        mov cx, 256
        rep insw
        pop bx
        clc
        ret
.err:
        pop bx
        stc
        ret

; Send the boot request from page 0.
send_request:
        push es
        mov ax, NET_RAM_SEG
        mov es, ax
        mov al, [v_server]
        mov [es:1], al          ; DID (the chip fills in SID)
        mov byte [es:2], 0F6h   ; COUNT: 10 data bytes, short packet
        mov di, 0F6h
        mov ax, 0FFFFh
        stosw
        mov ax, 0300h           ; 00 03
        stosw
        mov al, [v_attempt]
        stosb
        mov al, 0
        stosb
        mov ax, 'se'
        stosw
        mov al, 'g'
        stosb
        mov al, [v_type]
        stosb
        pop es
        mov dx, NET_COMMAND
        mov al, 03h             ; transmit page 0
        out dx, al
        mov dx, NET_STATUS
        mov cx, 0
.ta:
        in al, dx
        test al, ST_TA
        jnz .done
        loop .ta
.done:
        ret

; Receive into page 1, broadcasts included.
arm_receive:
        mov dx, NET_COMMAND
        mov al, 8Ch
        out dx, al
        ret

; Take the packet in page 1. CF = 1 once every block up to the last is in.
take_reply:
        push ds
        push es
        mov ax, NET_RAM_SEG
        mov ds, ax
        mov si, 200h
        mov al, [si + 2]        ; short packet: data from COUNT to 100h
        xor ah, ah
        or al, al
        jnz .short
        mov al, [si + 3]        ; long packet: data from COUNT (byte 3) to 200h
.short:
        add si, ax              ; DS:SI = the data
        cmp byte [si + 6], 'b'
        jne .ignore
        mov ax, WORK_SEG
        mov es, ax
        mov al, [si + 8]
        cmp al, [es:v_type]
        jne .ignore
        mov bx, [si + 9]        ; block
        cmp bx, 1024
        jae .ignore
        cmp byte [es:v_got], 0
        jne .known
        mov byte [es:v_got], 1  ; the first reply
        pusha
        mov si, msg_loading
        call say
        popa
.known:
        cmp word [si + 11], 0   ; last?
        je .notlast
        mov [es:v_last], bx
        mov ax, [si + 19]
        mov [es:v_entry], ax
        mov ax, [si + 21]
        mov [es:v_entry + 2], ax
        mov ax, [si + 23]
        mov [es:v_entry + 4], ax
        mov ax, [si + 25]
        mov [es:v_entry + 6], ax
.notlast:
        ; mark the block
        mov ax, bx
        mov cl, al
        and cl, 7
        shr ax, 3
        mov di, ax
        mov al, 1
        shl al, cl
        or [es:v_bitmap + di], al
        ; copy count bytes to seg:off
        mov cx, [si + 17]
        mov ax, [si + 13]
        mov di, [si + 15]
        add si, 29
        mov es, ax
        rep movsb
        ; complete?
        mov ax, WORK_SEG
        mov ds, ax
        mov bx, [v_last]
        cmp bx, 0FFFFh
        je .incomplete
.check:
        mov ax, bx
        mov cl, al
        and cl, 7
        shr ax, 3
        mov di, ax
        mov al, 1
        shl al, cl
        test [v_bitmap + di], al
        jz .incomplete
        or bx, bx
        jz .complete
        dec bx
        jmp .check
.complete:
        pop es
        pop ds
        stc
        ret
.ignore:
.incomplete:
        pop es
        pop ds
        clc
        ret

; ---- int 5Ch: the low functions (below 4Ah, and a few above) that the
; kernel's misl passes on to the ROM. The kernel calls them through near
; stubs (`mov ax,fn ; int 5Ch ; ret`), and misl.icon2 far-jumps here with the
; stack as the int left it (IP, CS, flags, the stub's return, the C
; arguments): after the three pushes below the arguments are at [bp+0Eh]
; and [bp+10h]. Answers are in AX (DX:AX for the 32-bit serial numbers).
; Meanings from the ICON kernel's own handlers (docs/nvram_rtc_disk_install.md
; §1.2); the NVRAM is the read-only image at ROM 7F60, so writes are ignored.
; This code runs with CS = FF00: addresses below are taken relative to INT5C_AT.
        times INT5C_AT - ($ - $$) db 0FFh
%define R(x) ((x) - INT5C_AT)
%define NV(n) [cs:R(NVRAM_AT) + (n) * 2]
int5c:
        push es
        push bx
        push bp
        mov bp, sp
        push si
        push di
        push cx
        mov si, ax
        sub si, 0Ah
        cmp si, 4Dh - 0Ah
        ja f_zero
        shl si, 1
        jmp [cs:si + R(fn_table)]

fn_table:
        dw R(f_0a),   R(f_0b),   R(f_0c),   R(f_zero), R(f_0e),   R(f_0f)    ; 0A-0F
        dw R(f_10),   R(f_11),   R(f_12),   R(f_13),   R(f_14),   R(f_15)    ; 10-15
        dw R(f_16),   R(f_17),   R(f_18),   R(f_19),   R(f_1a),   R(f_1b)    ; 16-1B
        dw R(f_getw), R(f_getw), R(f_getw), R(f_getw), R(f_getw), R(f_getw)  ; 1C-21
        dw R(f_getw), R(f_getw), R(f_setw), R(f_setw), R(f_setw), R(f_setw)  ; 22-27
        dw R(f_setw), R(f_setw), R(f_setw), R(f_setw), R(f_zero), R(f_2d)    ; 28-2D
        dw R(f_2e),   R(f_2f),   R(f_30),   R(f_31),   R(f_32),   R(f_33)    ; 2E-33
        dw R(f_34),   R(f_35),   R(f_zero), R(f_zero), R(f_zero), R(f_39)    ; 34-39
        dw R(f_zero), R(f_3b),   R(f_3c),   R(f_3d),   R(f_3e),   R(f_zero)  ; 3A-3F
        dw R(f_40),   R(f_zero), R(f_42),   R(f_zero), R(f_44),   R(f_zero)  ; 40-45
        dw R(f_46),   R(f_zero), R(f_zero), R(f_zero), R(f_zero), R(f_zero)  ; 46-4B
        dw R(f_zero), R(f_4d)                                                ; 4C-4D

; ES:BX = the sysblock (far pointer at 0000:0180), plus the first argument.
sysword:
        push ds
        xor bx, bx
        mov ds, bx
        les bx, [180h]
        pop ds
        ret

f_zero: xor ax, ax
        jmp out

; ---- Trackball (behaviour as release 5.00's misl.icon3r gives it). The
; kernel keeps one task slot, 15h, for the trackball manager: int 70h fn 4
; claims it for the calling task, fn 5 looks it up (ui_mgr does that to find
; /sys/tball_mgr). The kernel adds trackball packets to sysblock +82h/+80h.
; fn 2Eh: start the trackball: claim slot 15h, zero the position, return 15h
; (FFFFh when the slot can't be had). /sys/tball_mgr needs 15h back.
f_2e:   push word 15h
        call k70_4
        add sp, 2
        or ax, ax
        jnz .bad
        call sysword
        mov word [es:bx + 82h], 0
        mov word [es:bx + 80h], 0
        mov ax, 15h
        jmp out
.bad:   mov ax, 0FFFFh
        jmp out
; fn 2Fh: 1 if slot 15h is free, 0 if it is now, else FFFFh.
f_2f:   push word 15h
        call k70_5
        add sp, 2
        or ax, ax
        jz .one
        push word 15h
        call k70_5
        add sp, 2
        or ax, ax
        jnz .neg
        jmp out
.one:   mov ax, 1
        jmp out
.neg:   mov ax, 0FFFFh
        jmp out
; fn 30h, 31h: the trackball's X (+82h) and Y (+80h), counted from 8000h.
; /sys/icon_emul drives the ICON's two counter chips from them
; (docs/input_video.md §3.2), and takes them as unsigned: counted from 0, as
; misl.icon3r has them, every move across 0 was a leap of 32767 counts for
; the ICON programs that read the chips themselves (iPaint II).
f_30:   call sysword
        mov ax, [es:bx + 82h]
        xor ax, 8000h
        jmp out
f_31:   call sysword
        mov ax, [es:bx + 80h]
        xor ax, 8000h
        jmp out
; fn 32h (&a, &b): the trackball position, +82h then +80h; AX = +80h too.
f_32:   call sysword
        mov ax, [es:bx + 82h]
        mov di, [bp + 0Eh]
        mov [di], ax
        mov ax, [es:bx + 80h]   ; Y is also the answer: misl.icon3r leaves it in
        mov di, [bp + 10h]      ; AX, and the ICON programs' /sys/win_mgr takes
        mov [di], ax            ; its Y from there (code 35ED-35F3)
        jmp out
; Kernel calls, shaped like the C stubs (argument above the return address).
k70_4:  mov ax, 4
        int 70h
        ret
k70_5:  mov ax, 5
        int 70h
        ret

; ---- Display (semantics as release 5.00's misl.icon3r gives them).
; ES:DI = palette word i (argument 1) in the header at [F708]:0000.
palword:
        push dx
        mov dx, 0F708h
        in ax, dx
        mov es, ax
        mov di, [bp + 0Eh]
        and di, 0Fh
        shl di, 1
        pop dx
        ret

; fn 0Fh (bpp, width, height, seg): set the display mode.
f_0f:   mov ax, [bp + 0Eh]      ; (bpp, width, height, frame segment or 0)
        mov cx, [bp + 10h]
        mov dx, [bp + 12h]
        mov di, [bp + 14h]
        jmp setmode
; fn 0Ch: back to the console's own mode, kept in the sysblock (+98h bpp,
; +94h width, +96h height, +90h frame segment), as misl.icon3r does.
f_0c:   call sysword
        mov ax, [es:bx + 98h]
        mov cx, [es:bx + 94h]
        mov dx, [es:bx + 96h]
        mov di, [es:bx + 90h]
; AX = bits per pixel, CX = width, DX = height (240), DI = the frame buffer's
; segment (0: keep it; else the palette header moves to DI - 2).
setmode:
        cmp dx, 0F0h
        jne .bad
        mov si, ax
        mov bl, 0
        cmp cx, 280h
        jne .narrow
        cmp ax, 1
        je .set
        mov bl, 1
        cmp ax, 2
        je .set
        mov bl, 2
        cmp ax, 4
        je .set
        jmp .bad
.narrow:
        cmp cx, 140h
        jne .bad
        mov bl, 4
        cmp ax, 2
        je .set
        mov bl, 5
        cmp ax, 4
        je .set
.bad:   mov ax, 0FFFFh
        jmp out
.set:   mov dx, 0F700h
        in al, dx
        and al, 0F8h
        or al, bl
        and al, 7Fh
        out dx, al
        call sysword            ; +66h width, +6Ah bpp, +64h bytes/line, +68h height
        mov [es:bx + 66h], cx
        mov [es:bx + 6Ah], si
        mov ax, si
        mul cx
        shr ax, 3
        mov [es:bx + 64h], ax
        mov word [es:bx + 68h], 0F0h
        mov ax, di              ; a new frame buffer: move the palette header below it
        or ax, ax
        jz .done
        mov [es:bx + 62h], ax
        push ds
        mov dx, 0F708h
        in ax, dx
        mov ds, ax
        mov ax, di
        sub ax, 2
        mov es, ax
        xor si, si
        xor di, di
        mov cx, 16
        rep movsw
        pop ds
        out dx, ax
.done:  xor ax, ax
        jmp out

; fn 0Ah: clear the frame buffer, one 19200-byte plane per bit of the mode
; (1, 2 or 4), as misl.icon3r does; FFFFh in an unknown mode.
f_0a:   mov dx, 0F700h
        in al, dx
        and al, 7
        mov bx, 1
        cmp al, 0
        je .go
        cmp al, 4
        je .go
        mov bx, 2
        cmp al, 1
        je .go
        cmp al, 5
        je .go
        mov bx, 4
        cmp al, 2
        je .go
        mov ax, 0FFFFh
        jmp out
.go:    mov dx, 0F708h
        in ax, dx
        add ax, 2
        mov es, ax
.plane: xor ax, ax
        xor di, di
        mov cx, 2580h
        rep stosw
        mov ax, es
        add ax, 4B0h
        mov es, ax
        dec bx
        jnz .plane
        xor ax, ax
        jmp out

; fn 0Bh: the console's colours (sysblock +9Ah background, +9Ch text) back
; into palette words 0 and 1.
f_0b:   call sysword
        mov cx, [es:bx + 9Ah]
        mov si, [es:bx + 9Ch]
        mov dx, 0F708h
        in ax, dx
        mov es, ax
        mov [es:0], cx
        mov [es:2], si
        xor ax, ax
        jmp out

f_0e:   call palword            ; (i, r, g, b): palette word i
        mov ax, [bp + 10h]
        and ax, 7800h
        mov cl, 7               ; bits 11-14 -> 4-7
        shr ax, cl
        mov bx, ax
        mov ax, [bp + 12h]
        and ax, 7800h
        mov cl, 3               ; -> 8-11
        shr ax, cl
        or bx, ax
        mov ax, [bp + 14h]
        and ax, 7800h
        shl ax, 1               ; -> 12-15
        or bx, ax
        mov [es:di], bx
        xor ax, ax
        jmp out
f_10:   call palword            ; (i): bit 1 of word i
        mov ax, [es:di]
        and ax, 2
        shr ax, 1
        jmp out
f_11:   call palword            ; (i, &r, &g, &b): the reverse of 0Eh
        mov dx, [es:di]
        mov ax, dx
        and ax, 0F0h
        mov cl, 7
        shl ax, cl
        mov bx, [bp + 10h]
        mov [bx], ax
        mov ax, dx
        and ax, 0F00h
        mov cl, 3
        shl ax, cl
        mov bx, [bp + 12h]
        mov [bx], ax
        mov ax, dx
        and ax, 0F000h
        shr ax, 1
        mov bx, [bp + 14h]
        mov [bx], ax
        xor ax, ax
        jmp out
f_16:   call sysword            ; bpp
        mov ax, [es:bx + 6Ah]
        jmp out
f_17:   call sysword            ; bytes per line
        mov ax, [es:bx + 64h]
        jmp out
f_18:   call sysword            ; width
        mov ax, [es:bx + 66h]
        jmp out
f_19:   call sysword            ; height
        mov ax, [es:bx + 68h]
        jmp out
f_1a:   call sysword            ; frame-buffer segment
        mov ax, [es:bx + 62h]
        jmp out
f_46:   call sysword            ; (&a, &b) := sysblock +72h, +74h
        mov ax, [es:bx + 72h]
        mov si, [bp + 0Eh]
        mov [si], ax
        mov ax, [es:bx + 74h]
        mov si, [bp + 10h]
        mov [si], ax
        xor ax, ax
        jmp out
f_12:   mov ax, 2               ; as the ICON answers (unknown on an ICON2)
        jmp out
f_13:   mov ax, 3               ; machine kind: ICON2
        jmp out
f_15:   call sysword            ; [sys + a] := b
        add bx, [bp + 0Eh]
        mov ax, [bp + 10h]
        mov [es:bx], ax
        xor ax, ax
        jmp out
f_1b:   call sysword            ; [sys + a]
        add bx, [bp + 0Eh]
        mov ax, [es:bx]
        jmp out
; fn 1Ch-23h read, 24h-2Bh write (argument 1) the sysblock words below,
; one each, as release 5.00's misl.icon3r does (its table at 0021h). The
; ICON programs' window manager keeps its font and screen state there:
; /sys/win_mgr2 stops with "Default font segment lock failed!" without them.
f_getw: sub si, (1Ch - 0Ah) * 2
        mov si, [cs:si + R(sys_words)]
        call sysword
        mov ax, [es:bx + si]
        jmp out
f_setw: sub si, (24h - 0Ah) * 2
        mov si, [cs:si + R(sys_words)]
        call sysword
        mov ax, [bp + 0Eh]
        mov [es:bx + si], ax
        xor ax, ax
        jmp out
sys_words:
        dw 6Eh, 70h, 84h, 86h, 88h, 8Ah, 8Ch, 8Eh
; fn 14h: this node's number (the network chip's node register).
f_14:   push dx
        mov dx, 0F7ECh
        in al, dx
        xor ah, ah
        pop dx
        jmp out
f_2d:   mov bx, [bp + 0Eh]      ; NVRAM word n (the ICON2's has more than 16: 15/16 are the console colours)
        and bx, 1Fh
        shl bx, 1
        mov ax, [cs:bx + R(NVRAM_AT)]
        jmp out
f_33:   mov ax, NV(12)          ; boot-file selector
        and ax, 0Fh
        jmp out
f_34:   mov ax, NV(10)          ; boot server node
        xor ah, ah
        jmp out
f_35:   mov ax, NV(10)          ; own node
        mov al, ah
        xor ah, ah
        jmp out
f_39:   mov ax, NV(12)          ; loader-disable nibble: on an ICON2 in w12
        mov al, ah              ; bits 8-11 (w0 bits 12-15 hold the card)
        xor ah, ah
        and al, 0Fh
        jmp out
f_3b:   mov ax, NV(4)           ; software serial number
        mov dx, NV(3)
        jmp serial_out
f_3c:   mov ax, NV(18)          ; hardware serial number. On an ICON2 w1 holds
        mov dx, NV(17)          ; the card's ports (nv_config 1.10), so the serial
                                ; lives in w17-w18 (icon-emu's choice)
; fn 3Bh/3Ch (&long): store the number through the pointer, high word at +2,
; as every release 5.00 misl does (misl.icon1 0x699, nv_config reads the
; variable, not AX); return it in DX:AX too.
serial_out:
        mov di, [bp + 0Eh]
        or di, di
        jz out
        mov [di], ax
        mov [di + 2], dx
        jmp out
f_3d:   mov ax, 0F600h          ; the 80186 control block, where the ICON2 (and misl.icon3r) has it
        jmp out
f_3e:   mov ax, NV(0)
        jmp out
f_40:   mov ax, NV(13)          ; monitor type
        shr ax, 2
        and ax, 3
        jmp out
f_42:   mov ax, NV(13)
        shr ax, 6
        and ax, 3
        mov cl, al
        mov ax, 8
        shr ax, cl
        jmp out
f_44:   mov ax, NV(11)
        jmp out
f_4d:   mov ax, NV(0)
        shr ax, 2
        and ax, 1
out:
        pop cx
        pop di
        pop si
        pop bp
        pop bx
        pop es
        iret

; ---- The ROM data table: T = word [F000:FFE2] = FF40 (ROM 7F40).
        times (TABLE_T - 8000h) - 4Eh - ($ - $$) db 0FFh
warm_boot:                      ; [T-4Eh]: far pointer to the warm-boot entry
        dw start, 0F800h
        times (TABLE_T - 8000h) - 6 - ($ - $$) db 0FFh
        dw INT5C_AT + 8000h     ; [T-6]: int 5Ch handler, F000-relative paragraph offset
        dw 0                    ; [T-4]: keyboard tables for release 4.10; the emulator
                                ; builds them from its key map (icon2::keyboard_tables)
                                ; into ROM 7800h and sets this to F800h
        dw 0                    ; [T-2]: the 8x10 font (a font file: 20h header, 256 x 10
                                ; bytes); the emulator puts one at ROM 6000h and sets
                                ; this to E000h
        times NVRAM_AT - ($ - $$) db 0FFh
nvram:                          ; the 32-word NVRAM image (filled in by the emulator)
        times 32 dw 0FFFFh
        times 7FE2h - ($ - $$) db 0FFh
        dw TABLE_T              ; F000:FFE2
        times 7FF0h - ($ - $$) db 0FFh
reset:
        jmp 0F800h:start
        db 'ICON2 MIT'
        times 7FFEh - ($ - $$) db 0FFh
        db 0FBh                 ; F000:FFFE, the PC model byte: QDOS's HRDTYP.EXE
                                ; reads FFh as an ICON, FBh as an ICON2, FCh as
                                ; a PW300 or ICON3 (docs/icon2_hardware.md §16)
        times 8000h - ($ - $$) db 0FFh
