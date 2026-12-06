equalizer-advanced = ขั้นสูง
equalizer-simple = เรียบง่าย
equalizer-sound = เสียง
equalizer-profile-default = ค่าเริ่มต้น
equalizer-profile-new = โปรไฟล์ { $number }
equalizer-profile-pasted = วางโปรไฟล์แล้ว
equalizer-profile-name-hint = ชื่อโปรไฟล์
equalizer-save-as = บันทึกเป็นโปรไฟล์
equalizer-rename = เปลี่ยนชื่อโปรไฟล์
equalizer-delete = ลบโปรไฟล์
equalizer-bass = เบส
equalizer-treble = เสียงแหลม
equalizer-tone-reset = รีเซ็ตเป็น 0 dB
equalizer-preamp = ปรีแอมป์
equalizer-preamp-auto = อัตโนมัติ
equalizer-preamp-manual = คู่มือ
equalizer-decibels = dB
equalizer-hertz = Hz
equalizer-q = Q
equalizer-octaves = ต.ค
equalizer-no-gain = —
equalizer-filters = ตัวกรอง
equalizer-no-filters = ยังไม่มีตัวกรอง เพิ่มหนึ่งรายการ เลือกค่าที่ตั้งล่วงหน้าด้านบน หรือนำเข้าโปรไฟล์
equalizer-add-filter = เพิ่มตัวกรอง
equalizer-remove-filter = ลบตัวกรอง
equalizer-filter = กรอง { $number }
equalizer-filter-kind = ฟิลเตอร์ชนิด { $number }
equalizer-kind-peak = พีค
equalizer-kind-low-shelf = ชั้นวางต่ำ
equalizer-kind-high-shelf = ชั้นวางสูง
equalizer-kind-low-pass = ผ่านต่ำ
equalizer-kind-high-pass = ผ่านสูง
equalizer-kind-notch = รอยบาก
equalizer-kind-band-pass = วงดนตรีผ่าน
equalizer-kind-all-pass = ทุกอย่างผ่านไป
equalizer-transfer = นำเข้าและส่งออก
equalizer-import = นำเข้า
equalizer-export = ส่งออก
equalizer-import-file = นำเข้าไฟล์...
equalizer-export-file = ส่งออกไฟล์...
equalizer-imported = นำเข้า { $name }
equalizer-imported-skipped =
    นำเข้า { $name } โดยไม่มี { $count ->
        [one] หนึ่งบรรทัด
       *[other] เส้น { $count }
    }
equalizer-import-nothing = ไม่พบการตั้งค่าอีควอไลเซอร์ที่จะนำเข้า
equalizer-import-too-many =
    ไม่ได้นำเข้า: { $count ->
        [one] ตัวกรองหนึ่งเปิดอยู่
       *[other] ตัวกรอง { $count } เปิดอยู่
    } มากกว่าที่เก็บโปรไฟล์
equalizer-import-too-large = ไม่ได้นำเข้า: ข้อความมีขนาดเกิน 1 MB ซึ่งใหญ่เกินไปสำหรับโปรไฟล์อีควอไลเซอร์
equalizer-filter-limit = โปรไฟล์รองรับตัวกรอง { $max } ได้สูงสุด
equalizer-paste-empty = คลิปบอร์ดไม่มีข้อความ
equalizer-copied = คัดลอกโปรไฟล์เป็นข้อความ Equalizer APO
equalizer-exported = ส่งออกโปรไฟล์แล้ว
equalizer-file-unreadable = ไม่สามารถอ่านไฟล์ได้
equalizer-file-unwritable = ไม่สามารถเขียนไฟล์ได้
equalizer-value-refused = เก็บค่าเดิมไว้
equalizer-skipped-line = สาย { $line }: { $reason }
equalizer-skipped-more =
    และ { $count ->
        [one] อีกหนึ่ง
       *[other] { $count } เพิ่มเติม
    }
equalizer-skip-unknown-type = ตัวกรองประเภทที่ไม่รู้จัก { $name }
equalizer-skip-unreadable = ไม่ใช่ตัวกรองที่SonoraXสามารถอ่านได้
equalizer-skip-no-frequency = ไม่มีความถี่
equalizer-skip-no-gain = ไม่มีกำไร
equalizer-skip-no-width = ไม่มี Q หรือแบนด์วิธ
equalizer-skip-expression = ค่าที่เขียนเป็นนิพจน์
equalizer-skip-no-preamp = ปรีแอมป์ไม่ใช่ตัวเลข
equalizer-skip-unsupported = ไม่รองรับ { $name }
equalizer-rules = กฎของอุปกรณ์
equalizer-rule-other = อุปกรณ์อื่นใด
equalizer-rule-playing = กำลังเล่นอยู่ครับ
equalizer-rule-replaces = แทนที่กฎของมัน
equalizer-rule-choose-device = เลือกอุปกรณ์
equalizer-mode = โหมด
equalizer-preamp-level = ระดับปรีแอมป์
equalizer-no-gain-spoken = ไม่มีกำไร
equalizer-filter-frequency = กรองความถี่ { $number }
equalizer-filter-gain = กรองกำไรของ { $number }
equalizer-filter-width = กรองความกว้าง { $number }
equalizer-graph = การตอบสนองความถี่
equalizer-graph-detail =
    { $count ->
        [0] ไม่มีตัวกรอง
        [one] 1 ตัวกรอง
       *[other] ฟิลเตอร์ { $count }
    } ปรีแอมป์ที่ { $db } dB
equalizer-rule-device = อุปกรณ์
equalizer-rule-choose-sound = เลือกเสียง
equalizer-rule-add = เพิ่มกฎ
equalizer-rule-remove = ลบกฎ
equalizer-output-port = { $device } · { $port }
equalizer-invalid-frequency = ความถี่ต้องอยู่ระหว่าง { $low } และ { $high } Hz
equalizer-invalid-gain = อัตราขยายต้องอยู่ระหว่าง { $low } และ { $high } dB
equalizer-invalid-q = Q ต้องอยู่ระหว่าง { $low } และ { $high }
equalizer-invalid-octaves = แบนด์วิดท์ต้องอยู่ระหว่างอ็อกเทฟ { $low } และ { $high }
equalizer-invalid-shelf-octaves = ชั้นวางใช้ Q ไม่ใช่แบนด์วิดท์
equalizer-invalid-preamp = ปรีแอมป์ต้องอยู่ระหว่าง { $low } และ { $high } dB
equalizer-overload = การตัดโดย { $db } dB
equalizer-overload-slight = การตัดเฉือนต่ำกว่า 0.1 dB
equalizer-lower-preamp = ปรีแอมป์ตัวล่าง
equalizer-level = ระดับ
equalizer-status-bit-perfect = บิตที่สมบูรณ์แบบ
equalizer-status-bit-perfect-detail = สมบูรณ์แบบเล็กน้อยจากSonoraX
equalizer-status-server = เซิร์ฟเวอร์เสียงจะแปลงเป็น { $khz } kHz
equalizer-status-altered = ไม่สมบูรณ์แบบเล็กน้อยเนื่องจาก:
equalizer-status-separator = { ", " }
equalizer-status-equalized = EQ
equalizer-status-volume = ปริมาณ
equalizer-status-normalized = ทำให้เป็นมาตรฐาน
equalizer-status-direct = Soloist เล่นเสียงโดยตรง
equalizer-status-rate = { $from } → { $to } kHz
equalizer-status-bits = { $from } → บิต { $to }
equalizer-status-float = ลอย → บิต { $to }
equalizer-status-channels =
    { $from ->
        [1] โมโน
        [2] สเตอริโอ
       *[other] { $from } ช
    } → { $to ->
        [1] โมโน
        [2] สเตอริโอ
       *[other] { $to } ช
    }
response-graph-readout =
    { $frequency } · { $direction ->
        [up] +{ $gain }
        [down] -{ $gain }
       *[flat] { $gain }
    } dB
