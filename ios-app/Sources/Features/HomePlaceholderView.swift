import SwiftUI

struct HomePlaceholderView: View {
    @State private var snapshot = RuntimeSnapshot(
        statusSummary: "Đang khởi tạo...",
        documentsPath: ""
    )

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 14) {
                Text(snapshot.statusSummary)
                    .font(.headline)

                Text("Thư mục mở trong ứng dụng Tệp (Files):")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)

                Text(snapshot.documentsPath)
                    .font(.footnote.monospaced())
                    .textSelection(.enabled)

                Text("• Extensions/\n• Dictionaries/\n• Config/\n• logs/app.log")
                    .font(.body.monospaced())

                Spacer()
            }
            .padding()
            .navigationTitle("sBook")
            .onAppear {
                snapshot = CoreBridge.shared.bootstrap()
            }
        }
    }
}
