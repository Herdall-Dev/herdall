import CoreImage.CIFilterBuiltins
import SwiftUI

/// A QR code, always dark on white so every camera reads it.
struct QRCodeView: View {
    let payload: String
    var size: CGFloat = 196

    var body: some View {
        Group {
            if let image = Self.image(for: payload) {
                Image(nsImage: image).interpolation(.none).resizable().scaledToFit()
            } else {
                Text("Could not draw the code. Copy the link instead.")
                    .multilineTextAlignment(.center)
                    .foregroundStyle(.black)
            }
        }
        .frame(width: size, height: size)
        .padding(12)
        .background(.white, in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Pairing code. Scan it with the Herdall app on your phone.")
    }

    private static func image(for payload: String) -> NSImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(payload.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage?.transformed(by: CGAffineTransform(scaleX: 10, y: 10)),
              let image = CIContext().createCGImage(output, from: output.extent)
        else { return nil }
        return NSImage(cgImage: image, size: output.extent.size)
    }
}
