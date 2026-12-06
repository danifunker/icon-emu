; ICON2 (Disk card) hard-disk boot loader, the AT-disk sibling of lexload.asm
; (icon-core `lexicon` module; rebuild atload.bin with
; `nasm -f bin -o atload.bin atload.asm` after any change). MIT licensed.
;
; icon-emu's ICON2 ROM loads this (drive record +2 = first block, +4 = count)
; at 7000:0000 and far-calls it with DS = SS = 7000, as the ICON ROM does
; with lexload. The tool that installs it fills in the parameter block,
; which has lexload's layout.
;
; It reads PARM_COUNT sectors from PARM_LBA (0-based) to PARM_DEST:0000
; through the Disk card's AT task file at 1F0, then sets ES:BX, AX and CX
; and jumps far to the kernel's entry. On a read error it returns with
; AX = 1F3h.

        cpu 186
        org 0

        call start                      ; the ROM wants E8 here, and POP AX at the target
        db 'ATLOAD01'                   ; +3 magic
parm:                                   ; +0Bh parameter block
PARM_LBA      dw 0                      ; first sector of the image (0-based)
PARM_COUNT    dw 0                      ; sectors to read
PARM_DEST     dw 0060h                  ; destination segment
PARM_SPC      dw 0                      ; sectors per cylinder
PARM_SPT      dw 0                      ; sectors per track
PARM_FIRST    dw 1                      ; first sector number on a track (AT: 1)
PARM_ENTRY_IP dw 0
PARM_ENTRY_CS dw 0
PARM_BX       dw 0
PARM_ES       dw 0
PARM_AX       dw 0
PARM_CX       dw 0

AT_DATA  equ 1F0h
AT_COUNT equ 1F2h
AT_SEC   equ 1F3h
AT_CYLLO equ 1F4h
AT_CYLHI equ 1F5h
AT_SDH   equ 1F6h
AT_CMD   equ 1F7h

start:
        pop ax
        push cs
        pop ds
        cld
        mov si, [PARM_LBA]
        mov cx, [PARM_COUNT]
        mov ax, [PARM_DEST]
        mov es, ax
.next:
        jcxz .done
        push cx
        call read_sector                ; sector SI to ES:0000
        pop cx
        jc .fail
        mov ax, es
        add ax, 20h
        mov es, ax
        inc si
        dec cx
        jmp .next
.done:
        mov bx, [PARM_BX]
        mov ax, [PARM_ES]
        mov es, ax
        mov cx, [PARM_CX]
        mov ax, [PARM_AX]
        jmp far [PARM_ENTRY_IP]
.fail:
        mov ax, 1F3h
        retf

; Read 0-based sector SI into ES:0000. Carry set on error.
read_sector:
        mov ax, si
        xor dx, dx
        div word [PARM_SPC]             ; AX = cylinder, DX = sector in cylinder
        mov bx, ax
        mov ax, dx
        xor dx, dx
        div word [PARM_SPT]             ; AX = head, DX = sector in track
        add dx, [PARM_FIRST]
        mov ah, al                      ; AH = head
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
        or al, 0A0h                     ; drive 0
        mov dx, AT_SDH
        out dx, al
        mov al, 1
        mov dx, AT_COUNT
        out dx, al
        mov al, 20h                     ; READ SECTORS
        mov dx, AT_CMD
        out dx, al
        mov cx, 0
.wait:
        in al, dx
        test al, 80h                    ; BSY
        jz .ready
        loop .wait
        stc
        ret
.ready:
        test al, 01h                    ; ERR
        jnz .err
        test al, 08h                    ; DRQ
        jz .err
        mov dx, AT_DATA
        xor di, di
        mov cx, 256
        rep insw
        clc
        ret
.err:
        stc
        ret
