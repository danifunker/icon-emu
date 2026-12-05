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
;   2. reads its settings from the 16-word NVRAM image at ROM 7F60 (the
;      emulator fills it in): w10 = own node (high) / boot server (low),
;      w12 bits 0-4 = boot type;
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
        mov ax, WORK_SEG
        mov ss, ax
        mov sp, 0FFFEh
        mov ds, ax
        mov es, ax
        xor di, di
        mov cx, 90h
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

request:
        call send_request
        call arm_receive
.wait:
        mov cx, 0               ; about 0.3 s of polling before asking again
        mov bx, 8
.poll:
        mov dx, NET_STATUS
        in al, dx
        test al, ST_RI
        jnz .got
        loop .poll
        dec bx
        jnz .poll
        inc byte [v_attempt]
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

; ---- int 5Ch: the low functions (below 4Ah) the kernel's misl passes on.
; Called as `mov ax,fn ; int 5Ch` from a near stub: after the three pushes
; below, the C arguments are at [bp+10h] and [bp+12h]. Answers are AX.
        times INT5C_AT - ($ - $$) db 0FFh
int5c:
        push es
        push bx
        push bp
        mov bp, sp
        cmp ax, 13h
        je .kind
        cmp ax, 12h
        je .two
        cmp ax, 48h
        je .zero
        cmp ax, 2Dh
        je .nvram
        cmp ax, 3Dh
        je .ff00
        xor ax, ax              ; everything else: 0 for now (B10 fills these in)
        jmp .out
.kind:
        mov ax, 3               ; machine kind: ICON2
        jmp .out
.two:
        mov ax, 2               ; as the ICON answers (unknown on an ICON2)
        jmp .out
.zero:
        xor ax, ax              ; NVRAM healthy
        jmp .out
.ff00:
        mov ax, 0FF00h          ; as the ICON answers (unknown on an ICON2)
        jmp .out
.nvram:
        mov bx, [bp + 10h]      ; word n of the NVRAM image
        and bx, 0Fh
        shl bx, 1
        mov ax, [cs:bx + NVRAM_AT - INT5C_AT]
.out:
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
        dw 0                    ; [T-4]: keyboard tables (not used by release 5.00)
        dw 0                    ; [T-2]
        times NVRAM_AT - ($ - $$) db 0FFh
nvram:                          ; the 16-word NVRAM image (filled in by the emulator)
        times 16 dw 0FFFFh
        times 7FE2h - ($ - $$) db 0FFh
        dw TABLE_T              ; F000:FFE2
        times 7FF0h - ($ - $$) db 0FFh
reset:
        jmp 0F800h:start
        db 'ICON2 MIT'
        times 8000h - ($ - $$) db 0FFh
