package io.keyala.android

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.qrcode.QRCodeWriter
import org.junit.Assert.*
import org.junit.Test

class ScannerTest {
    @Test fun bundledDecoderReadsBothPairingLengths() {
        for (code in listOf("ky-test", "KY-ABCD1234")) {
            val size = 300
            val matrix = QRCodeWriter().encode(code, BarcodeFormat.QR_CODE, size, size)
            val pixels = IntArray(size * size) { if (matrix[it % size, it / size]) 0 else 0xffffff }
            val image = BinaryBitmap(HybridBinarizer(RGBLuminanceSource(size, size, pixels)))
            val link = scannedLink(QRCodeReader().decode(image).text)
            assertEquals(ReviewLink("connect", code.uppercase()), reviewLink(link, "https://example.org"))
        }
    }

    @Test fun preservesCaseAndRejectsForeignHosts() {
        val origin = "https://example.org"
        assertEquals("KC-AbCd1234", scannedLink(" KC-AbCd1234 "))
        assertEquals("AbC", reviewLink(scannedLink("$origin/enroll/AbC"), origin)?.id)
        assertNull(reviewLink(scannedLink("https://other.invalid/connect/KY-TEST"), origin))
        assertNull(reviewLink(scannedLink("KY-TEST?key=a"), origin))
    }
}
