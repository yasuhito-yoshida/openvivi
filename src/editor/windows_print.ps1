$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Drawing
$inputReader = [IO.StreamReader]::new([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
$printer = $inputReader.ReadLine()
$copies = [int]$inputReader.ReadLine()
$pages = $inputReader.ReadToEnd().Split([char]12)
$document = [Drawing.Printing.PrintDocument]::new()
$font = [Drawing.Font]::new('MS Gothic', 10)
try {
    $document.DocumentName = 'OpenViVi'
    $document.PrinterSettings.PrinterName = $printer
    if (!$document.PrinterSettings.IsValid) { throw 'Printer unavailable' }
    $document.PrinterSettings.Copies = $copies
    $document.DefaultPageSettings.Margins = [Drawing.Printing.Margins]::new(50,50,50,50)
    $script:index = 0
    $document.add_PrintPage({
        param($sender, $eventArgs)
        $bounds = $eventArgs.MarginBounds
        $step = $bounds.Height / 55.0
        $y = $bounds.Top
        foreach ($line in $pages[$script:index].Split([char]10)) {
            $eventArgs.Graphics.DrawString($line, $font, [Drawing.Brushes]::Black, [single]$bounds.Left, [single]$y)
            $y += $step
        }
        $script:index++
        $eventArgs.HasMorePages = $script:index -lt $pages.Length
    })
    $document.Print()
} finally {
    $font.Dispose()
    $document.Dispose()
    $inputReader.Dispose()
}
