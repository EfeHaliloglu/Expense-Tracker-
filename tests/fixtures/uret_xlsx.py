"""Sentetik Excel ekstresi üretir: tests/fixtures/ornek_excel.xlsx

Kullanım (depo kökünden):  python -I tests/fixtures/uret_xlsx.py

Neden betik? .xlsx bir zip dosyasıdır ve elle okunamaz; içeriğin nasıl üretildiği
depoda dursun ki fixture'ın GERÇEK banka verisi olmadığı ve yeniden üretilebildiği
görülsün. Yalnızca standart kütüphane kullanılır. Zip zaman damgaları sabittir, bu yüzden
çıktı her çalıştırmada bayt bayt aynıdır.
"""

import zipfile
from datetime import date
from xml.sax.saxutils import escape

OUT = "tests/fixtures/ornek_excel.xlsx"
EPOCH = date(1899, 12, 30)  # Excel'in gün sayacının başlangıcı


def serial(y, m, d):
    return (date(y, m, d) - EPOCH).days


def text(ref, value):
    return f'<c r="{ref}" t="inlineStr"><is><t>{escape(value)}</t></is></c>'


def number(ref, value):
    return f'<c r="{ref}"><v>{value}</v></c>'


def day(ref, y, m, d):
    # s="1": tarih biçimli stil (styles.xml). Stil olmazsa Excel sayıyı düz sayı sanar.
    return f'<c r="{ref}" s="1"><v>{serial(y, m, d)}</v></c>'


rows = [
    [text("A1", "Tarih"), text("B1", "Açıklama"), text("C1", "Borç"), text("D1", "Alacak")],
    # 1: tarih hücresi + sayı hücreleri
    [day("A2", 2026, 11, 3), text("B2", "MİGROS ATAŞEHİR"), number("C2", "245.8")],
    [day("A3", 2026, 11, 4), text("B3", "MAAŞ"), "", number("D3", "50000")],
    [day("A4", 2026, 11, 5), text("B4", "NETFLIX.COM"), number("C4", "149.99")],
    # 4: tarih ve tutar METİN hücresi (bazı bankalar böyle verir)
    [text("A5", "07.11.2026"), text("B5", "BİM MARKET"), text("C5", "312,40")],
    # 5: bilerek hatalı: hem borç hem alacak dolu
    [day("A6", 2026, 11, 8), text("B6", "HATALI SATIR"), number("C6", "10"), number("D6", "10")],
    # 6: bilerek hatalı: tarih okunamıyor
    [text("A7", "yarın"), text("B7", "BOZUK TARİH"), number("C7", "5")],
]

sheet = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
    '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>'
    + "".join(f'<row r="{i}">{"".join(cells)}</row>' for i, cells in enumerate(rows, start=1))
    + "</sheetData></worksheet>"
)

files = {
    "[Content_Types].xml": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
        '<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
        '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
        "</Types>"
    ),
    "_rels/.rels": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>'
        "</Relationships>"
    ),
    "xl/workbook.xml": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
        '<sheets><sheet name="Ekstre" sheetId="1" r:id="rId1"/></sheets></workbook>'
    ),
    "xl/_rels/workbook.xml.rels": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>'
        '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>'
        "</Relationships>"
    ),
    "xl/styles.xml": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
        '<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>'
        '<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>'
        '<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>'
        '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
        '<cellXfs count="2">'
        '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>'
        '<xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>'
        "</cellXfs></styleSheet>"
    ),
    "xl/worksheets/sheet1.xml": sheet,
}

with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as archive:
    for name, content in files.items():
        info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(info, content.encode("utf-8"))

print("yazıldı:", OUT)
