/* Linker script: where the kernel sits in memory. The boot loader maps it in the top 2 GiB of
   the address space; the boot protocol's requests come first, then code, read-only data and data, each in
   its own loadable segment. */

OUTPUT_FORMAT(elf64-x86-64)
OUTPUT_ARCH(i386:x86-64)

ENTRY(kmain)

PHDRS
{
    requests PT_LOAD;
    text     PT_LOAD;
    rodata   PT_LOAD;
    data     PT_LOAD;
}

SECTIONS
{
    /* The boot protocol (Limine's) wants the kernel in the top 2 GiB of the address space. */
    . = 0xffffffff80000000;

    .requests : {
        KEEP(*(.requests_start_marker))
        KEEP(*(.requests))
        KEEP(*(.requests_end_marker))
    } :requests

    . += CONSTANT(MAXPAGESIZE);

    .text : {
        /* The code that takes the processor into and out of an app, on pages of its own:
           page table isolation (src/pti.rs) shows an app these and no other code. */
        . = ALIGN(4096);
        __theos_entry_start = .;
        *(.text.theos_entry .text.theos_entry.*)
        . = ALIGN(4096);
        __theos_entry_end = .;
        *(.text .text.*)
    } :text

    . += CONSTANT(MAXPAGESIZE);

    .rodata : {
        *(.rodata .rodata.*)
    } :rodata

    . += CONSTANT(MAXPAGESIZE);

    .data : {
        *(.data .data.*)
    } :data

    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    } :data

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note .note.*)
    }
}
