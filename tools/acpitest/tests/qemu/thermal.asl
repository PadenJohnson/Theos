/*
 * A laptop that warms up, for QEMU, which has no thermal zones: `./test.sh --smp 4
 * --acpi-table tools/acpitest/tests/qemu/thermal.aml --expect-exit --seconds 150` adds it as
 * an SSDT. The zone reads 40 °C the first time it's asked and a degree warmer each second
 * after (the AML timer): its fan goes on at 50 °C (_AC0, through a power resource, with the
 * fan's speed from _FST), the processor is held down past 60 °C (_PSV), and past 75 °C
 * (_CRT), twice in a row, Theos turns the computer off. A lid makes Theos run the firmware's
 * code at all (it leaves desktops alone).
 * Build with `iasl thermal.asl` (Debian: acpica-tools).
 */
DefinitionBlock ("", "SSDT", 2, "SOLON", "THERMAL", 1)
{
    Scope (\_SB)
    {
        Device (LID1)
        {
            Name (_HID, EisaId ("PNP0C0D"))
            Method (_LID, 0, NotSerialized) { Return (One) }
        }
        // The fan, switched by its power resource; its speed while on.
        Name (FANS, Zero)
        PowerResource (FPR0, 0, 0)
        {
            Method (_STA, 0, NotSerialized) { Return (FANS) }
            Method (_ON, 0, NotSerialized) { FANS = One }
            Method (_OFF, 0, NotSerialized) { FANS = Zero }
        }
        Device (FAN0)
        {
            Name (_HID, EisaId ("PNP0C0B"))
            Name (_PR0, Package (0x01) { FPR0 })
            Method (_FST, 0, NotSerialized)
            {
                Name (FST0, Package (0x03) { Zero, Zero, Zero })
                FST0 [One] = FANS
                FST0 [0x02] = (FANS * 3100)
                Return (FST0)
            }
        }
    }
    Scope (\_TZ)
    {
        Name (T0, Zero)
        ThermalZone (TZ0)
        {
            // Tenths of a kelvin: 2732 is 0 °C.
            Method (_TMP, 0, NotSerialized)
            {
                If ((T0 == Zero)) { T0 = Timer }
                Local0 = ((Timer - T0) / 10000000)
                Return ((3132 + (Local0 * 10)))
            }
            Method (_AC0, 0, NotSerialized) { Return (3232) }
            Name (_AL0, Package (0x01) { \_SB.FPR0 })
            Method (_PSV, 0, NotSerialized) { Return (3332) }
            Name (_PSL, Package (0x00) {})
            Method (_CRT, 0, NotSerialized) { Return (3482) }
        }
    }
}
