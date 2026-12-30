<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo/lockup-dark.svg">
  <img src="./assets/logo/lockup-light.svg" alt="Credenza" height="96">
</picture>

# Credenza

Game, video, nhạc và truyện tranh trên TV, điều khiển bằng tay cầm. Dành cho Linux, viết bằng Rust.

[English](./README.md) · Tiếng Việt

Credenza tạo thư viện từ các thư mục của bạn và mở từng nội dung bằng trình phát phù hợp: game bằng
[RetroArch](https://www.retroarch.com) và các giả lập khác, video bằng [mpv](https://mpv.io), nhạc và truyện bằng trình phát riêng của Credenza.

**Tình trạng:** đang ở giai đoạn đầu, chưa có bản phát hành.

## Tính năng

- **Thư viện:** ảnh bìa và mô tả lấy từ file của bạn, hoặc từ mạng nếu bạn cho phép; có bộ sưu tập, mục yêu thích và mở tiếp từ chỗ đang dở.
- **Game:** các máy chơi game cổ điển, PlayStation 2 và 3, PSP, Dreamcast, Xbox, và game PC cho Linux. Giả lập được tự tải và cài đặt sẵn; file BIOS mà một số máy cần thì bạn tự thêm.
- **Giao diện:** mỗi loại nội dung có theme riêng, dùng được ngay, chỉnh được, và [viết bằng Slint](./docs/THEMES.md) nếu bạn muốn tự làm.
- **Toàn màn hình hoặc trang trí:** game có ảnh bìa và tay cầm xung quanh, nhạc có lời bài hát và đĩa than quay.
- **Lớp phủ:** nút *Guide* mở nhạc và trình duyệt ngay trên nội dung đang chạy.
- **Chụp và quay:** [ảnh và video](./docs/CAPTURES.md) màn hình, bấm từ tay cầm.
- **Công cụ:** [trình quản lý file](./docs/FILE_EXPLORER.md), trình duyệt web, và [dòng lệnh](./docs/COMMAND_LINE.md) cho script.

## Cài đặt

Dành cho máy tính 64-bit (x86-64). Có hai cách:

| | Dành cho | Bạn có |
|---|---|---|
| **Flatpak** | máy đang dùng Linux có desktop | một ứng dụng như mọi ứng dụng khác |
| **Image** | máy chỉ để dùng với TV | cả một hệ thống, bật lên là vào Credenza |

Khi chưa có [bản phát hành](https://github.com/zen8labs/Credenza/releases) đầu tiên, bạn tự dựng file cài:

```sh
git clone https://github.com/zen8labs/Credenza.git
cd Credenza
```

Trong lần chạy đầu, Credenza tải các giả lập và trình duyệt, khoảng 700 MB.

### Flatpak

Cần có `git`, `make` và `flatpak`.

```sh
make flatpak
flatpak install --user target/flatpak/credenza-*.flatpak
flatpak run io.github.magiskboy.Credenza
```

### Image

Cần có `git`, `make`, `podman`, Rust cài bằng [rustup](https://rustup.rs) và một ổ đĩa từ 16 GB. Image chưa có driver cho card NVIDIA.

```sh
make image    # target/image/credenza-<phiên bản>-x86_64.img.xz
```

Ghi file đó vào ổ đĩa bằng [balenaEtcher](https://etcher.balena.io), rồi khởi động máy từ ổ đĩa ấy.
**Việc này xoá toàn bộ ổ đĩa.** Các bước đầy đủ có trong [`docs/IMAGE.md`](./docs/IMAGE.md) (tiếng Anh).

## Phát triển

```sh
make retroarch    # một lần, để chơi game
make run          # dựng Credenza và mở trong cửa sổ
make              # liệt kê mọi lệnh
```

[`DEVELOPMENT.md`](./DEVELOPMENT.md) cho biết cần cài những gì và mọi thứ hoạt động ra sao. Người đóng góp, dù là người hay agent, đều theo [`AGENT.md`](./AGENT.md).

## Giấy phép

[GPL-3.0-only](./LICENSE). Những thành phần đi kèm có giấy phép riêng; một số core libretro không được dùng cho mục đích thương mại.
