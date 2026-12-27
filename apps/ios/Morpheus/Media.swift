import AVKit
import QuickLook
import SwiftUI

/// A file of a message fetched whole into a temporary place, for the player, the preview and the share sheet.
enum MediaFile {
    static func url(_ media: MediaHandle, name: String) async -> URL? {
        guard let data = await media.file() else { return nil }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("media-\(abs(media.key().hashValue))", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appendingPathComponent(name.isEmpty ? "file" : name)
        guard (try? data.write(to: file)) != nil else { return nil }
        return file
    }
}

/// The full-screen picture: pinch to zoom, double-tap to zoom in and out, drag down to close, share at the corner.
struct PictureViewer: View {
    @Environment(\.dismiss) private var dismiss
    let media: MediaHandle
    let caption: String
    @State private var image: UIImage?
    @State private var scale: CGFloat = 1
    @State private var settled: CGFloat = 1
    @State private var offset: CGSize = .zero

    var body: some View {
        ZStack {
            Color(rgb: 0x000000).ignoresSafeArea()
            if let image {
                Image(uiImage: image).resizable().scaledToFit() // lint-ok: the viewer labels the picture below
                    .scaleEffect(scale)
                    .offset(offset)
                    .gesture(MagnifyGesture().onChanged { scale = max(1, settled * $0.magnification) }.onEnded { _ in
                        settled = scale
                        if scale <= 1.01 { withAnimation(.snappy) { offset = .zero } }
                    })
                    .simultaneousGesture(DragGesture().onChanged { value in
                        offset = value.translation
                    }.onEnded { value in
                        if scale <= 1.01, value.translation.height > 120 {
                            dismiss()
                        } else {
                            withAnimation(.snappy) { offset = scale > 1.01 ? offset : .zero }
                        }
                    })
                    .onTapGesture(count: 2) {
                        withAnimation(.snappy) { scale = scale > 1.01 ? 1 : 2.5; settled = scale; offset = .zero }
                    }
                    .accessibilityLabel(caption.isEmpty ? "Picture" : caption)
                    .accessibilityAddTraits([.isImage, .isButton])
            } else {
                ProgressView().tint(.white)
            }
        }
        .overlay(alignment: .topLeading) {
            Button { dismiss() } label: {
                Image(systemName: "xmark").font(.body.bold()).frame(width: 44, height: 44).contentShape(Circle())
            }
            .glass(in: Circle(), interactive: true)
            .padding(16)
            .accessibilityLabel("Close")
            .testID("viewer-close")
        }
        .overlay(alignment: .topTrailing) {
            if let image {
                ShareLink(item: Image(uiImage: image), preview: SharePreview(caption.isEmpty ? "Picture" : caption, image: Image(uiImage: image))) {
                    Image(systemName: "square.and.arrow.up").font(.body.bold()).frame(width: 44, height: 44).contentShape(Circle())
                }
                .glass(in: Circle(), interactive: true)
                .padding(16)
                .accessibilityLabel("Share")
            }
        }
        .preferredColorScheme(.dark)
        .eases(image != nil)
        .task {
            if let data = await media.file() { image = UIImage(data: data) }
        }
        .testID("picture-viewer")
    }
}

/// A video as its poster with a play button (the shape is the event's, so the row has its size before anything is fetched); tapping plays it.
struct VideoTile: View {
    @Environment(AppModel.self) private var model
    let name: String
    let media: MediaHandle
    let poster: MediaHandle?
    let width: UInt32?
    let height: UInt32?
    @State private var thumb: UIImage?
    @State private var playing: URL?
    @State private var loading = false

    private var ratio: CGFloat {
        guard let width, let height, width > 0, height > 0 else { return 16 / 9 }
        return CGFloat(width) / CGFloat(height)
    }

    var body: some View {
        Button {
            guard !loading else { return }
            loading = true
            Task {
                playing = await MediaFile.url(media, name: name)
                loading = false
            }
        } label: {
            ZStack {
                if let thumb { Image(uiImage: thumb).resizable().scaledToFill().accessibilityHidden(true) } else { model.theme.raised }
                Group {
                    if loading { ProgressView() } else { Image(systemName: "play.fill").font(.title2).accessibilityHidden(true) }
                }
                .frame(width: 56, height: 56)
                .glass(in: Circle())
            }
            .eases(thumb != nil)
            .eases(loading)
            .aspectRatio(ratio, contentMode: .fit)
            .frame(maxWidth: 320)
            .clipShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Play video \(name)")
        .testID("video-message")
        .fullScreenCover(item: Binding(get: { playing.map(PlayURL.init) }, set: { if $0 == nil { playing = nil } })) { item in
            VideoPlayer(player: AVPlayer(url: item.url)).ignoresSafeArea()
                .overlay(alignment: .topLeading) {
                    Button { playing = nil } label: { Image(systemName: "xmark").font(.body.bold()).frame(width: 44, height: 44) }
                        .glass(in: Circle(), interactive: true).padding(16).accessibilityLabel("Close")
                }
        }
        .task {
            if let poster, let data = await poster.thumbnail(width: 640, height: 640) { thumb = UIImage(data: data) }
        }
    }
}

private struct PlayURL: Identifiable {
    let url: URL
    var id: URL { url }
}

/// A file or an audio clip as a row: its icon, name and size; tapping fetches it and opens the system preview (audio plays there too).
struct FileRow: View {
    @Environment(AppModel.self) private var model
    let file: FileBody
    @State private var preview: URL?
    @State private var loading = false

    var body: some View {
        Button {
            guard !loading else { return }
            loading = true
            Task {
                preview = await MediaFile.url(file.media, name: file.name)
                loading = false
            }
        } label: {
            HStack(spacing: 12) {
                Group {
                    if loading { ProgressView() } else { Image(systemName: symbol).font(.title3).accessibilityHidden(true) }
                }
                .frame(width: 40, height: 40)
                .foregroundStyle(model.theme.onAccentSolid)
                .background(model.theme.accentSolid, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .eases(loading)
                VStack(alignment: .leading, spacing: 2) {
                    Text(file.name).font(.subheadline.bold()).foregroundStyle(model.theme.text).lineLimit(1)
                    if let size = file.size {
                        Text(ByteCountFormatter.string(fromByteCount: Int64(size), countStyle: .file)).font(.caption).foregroundStyle(model.theme.muted)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(8)
            .frame(maxWidth: 320, minHeight: 56, alignment: .leading)
            .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
        .buttonStyle(.plain)
        .quickLookPreview($preview)
        .accessibilityLabel("File \(file.name)")
        .testID("file-message")
    }

    private var symbol: String {
        switch file.kind {
        case .audio: "waveform"
        case .video: "film"
        default: "doc.fill"
        }
    }
}

/// Many pictures and clips as one message: two columns of tiles.
struct GalleryGrid: View {
    let gallery: GalleryBody

    var body: some View {
        LazyVGrid(columns: [GridItem(.flexible(), spacing: 4), GridItem(.flexible(), spacing: 4)], spacing: 4) {
            ForEach(Array(gallery.items.enumerated()), id: \.offset) { _, item in
                if item.kind == .video {
                    VideoTile(name: item.name, media: item.media, poster: item.thumbnail, width: item.width, height: item.height)
                } else {
                    MediaImage(media: item.media, caption: item.name, width: item.width, height: item.height)
                }
            }
        }
        .frame(maxWidth: 320)
    }
}
