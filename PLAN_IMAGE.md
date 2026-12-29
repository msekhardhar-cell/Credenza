# Kế hoạch: Credenza thành một file `.img`

> Viết bằng tiếng Việt theo yêu cầu. Mã, chú thích, commit và tài liệu khác vẫn bằng tiếng Anh.

**Trạng thái (2026-12-30):** đã được duyệt, giai đoạn 0 đã xong, đang làm giai đoạn 1. Nối tiếp [`PLAN.md`](./PLAN.md), nhánh `session-6-leave`.

## 1. Mục tiêu

Hai cách phát hành từ cùng một mã nguồn:

| | Trên desktop | Không có desktop |
|---|---|---|
| Người dùng nhận | Flatpak, như hiện nay | Một file `.img` có sẵn Linux và Credenza |
| `hub-compositor` | cửa sổ (`--no-default-features`) | thẳng ra màn hình (`direct`) |
| Hệ thống | của người dùng | của ta: Fedora vừa đủ để chạy Credenza |

Người dùng ghi `.img` vào ổ cứng, bật máy, trả lời vài câu hỏi rồi chơi. Không phải gõ lệnh nào.

## 2. Đã quyết định

1. Driver đóng sẵn trong image, gồm cả firmware của AMD (31 MB). **Chỉ trừ GPU NVIDIA**: hệ thống tự quét và tự cài.
2. **`.img` thuần, không có trình cài đặt.** Ghi thẳng vào ổ.
3. Bản đầu cho máy **x86_64 dùng đồ hoạ Intel hoặc AMD**. NVIDIA làm sau bản đầu (giai đoạn 5).
4. Image **vừa đủ nhẹ**, không có thành phần thừa.
5. Vẫn như trước: chỉ thử trong QEMU/KVM, không merge vào `main` khi chưa được yêu cầu.

## 3. Số đo dẫn tới lựa chọn (2026-12-30)

| | Nén |
|---|---|
| `fedora-bootc:44`, chưa có đồ hoạ, âm thanh, mpv | 1058 MB |
| `ublue-os/base-main:44` | 3054 MB |
| **Fedora tối thiểu, đã có đồ hoạ, âm thanh, mpv và firmware** | **816 MB** (518 gói, 1629 MB khi giải nén) |
| RetroArch và các core | 120 MB |
| Các chương trình của Credenza | 56 MB |

Vậy image vào khoảng **1 GB khi nén**, chưa tính phân vùng khởi động. GitHub nhận mỗi file dưới 2 GiB.

- **Phần nặng nhất:** `mesa-vulkan-drivers` 182 MB, `llvm-libs` 147 MB, kernel và module 248 MB, firmware 271 MB.
- **GPU AMD chỉ cần thêm firmware**, gói `amd-gpu-firmware`, 31 MB, chưa tính trong bảng. Kernel và Mesa đã có phần còn lại.
- **Chưa có driver GPU vẫn dùng được.** Đã thử trong máy ảo UEFI không có driver đồ hoạ: Credenza và một game vẫn hiện, qua `simpledrm`, độ phân giải cố định và vẽ bằng CPU. Khởi động bằng BIOS thì không có hình.

## 4. Thiết kế

### 4.1 Nền: Fedora tối thiểu, dựng bằng mkosi
Không dùng bootc. Nó nặng hơn hẳn, và `/usr` chỉ đọc nên gói cài lúc đang chạy sẽ mất khi khởi động lại, trái với quyết định 1. Đánh đổi: không có sẵn cách quay lại cả hệ thống, nên dùng snapshot của btrfs trước mỗi lần cập nhật.

- **Khởi động:** `shim` (Microsoft ký) → `grub2` (Fedora ký) → kernel. Fedora không có `systemd-boot` đã ký. `grub2` đọc thẳng các mục mà `kernel-install` ghi vào phân vùng khởi động, nên kernel cập nhật sau này đi đúng đường đó, và các kernel cũ vẫn còn trong menu (giữ Shift).
- `packaging/image/`: cấu hình mkosi, danh sách gói, file đặt thêm. Dựng trong container, như `scripts/vm/build.sh`.
- Một danh sách gói duy nhất, mỗi gói một lý do. Không cài gói "nên có" (`install_weak_deps=False`), không tài liệu.
- Script dựng báo lỗi khi file nén vượt **1,2 GB**, để image không phình dần.
- Chỉ UEFI. Phân vùng gốc tự nới hết ổ ở lần khởi động đầu (`systemd-repart`).

### 4.2 Khởi động
Firmware → kernel → tự đăng nhập người dùng `credenza` ở tty1 → `hub-desktop`. Thoát thì về dòng lệnh. Hub hỏng thì chạy lại, quá ba lần trong một phút thì dừng ở dòng lệnh kèm lý do.

### 4.3 Quyền
Credenza **không** chạy bằng root. Việc cần quyền đi qua dịch vụ hệ thống sẵn có và luật polkit hẹp: NetworkManager, BlueZ, logind, `timedated`, `udisks2`, và về sau đúng một service của ta để cài driver NVIDIA. Không có SSH, không dịch vụ nào nghe từ mạng, không mật khẩu mặc định.

### 4.4 Driver NVIDIA (giai đoạn 5)
`credenza-drivers.service` (root, chạy một lần rồi thoát):
1. Đọc `/sys/bus/pci/devices`, tìm card đồ hoạ theo mã hãng.
2. Tra một bảng cố định trong mã: mã hãng → tên gói. Không nhận tên gói từ bên ngoài.
3. Thiếu thì cài bằng `dnf`, từ kho có chữ ký.
4. Báo tiến độ cho Hub. Xong thì mời khởi động lại.

Không có mạng thì vẫn dùng được bằng CPU, và thử lại khi có mạng. Cài hỏng thì máy vẫn như trước khi cài.

### 4.5 Cập nhật
Credenza thành một gói RPM trong kho riêng có chữ ký, nên `dnf` cập nhật cả hệ thống lẫn Credenza theo một đường. Chỉ tải khi người dùng chọn, cài lúc khởi động lại, có snapshot trước đó để quay về.

## 5. Các giai đoạn

### Giai đoạn 0: bản Flatpak không bị hỏng
- [x] 0.1 Dựng Flatpak trọn vẹn từ `session-6-leave`
- [x] 0.2 Thử trong máy ảo có GNOME đầy đủ: bốn loại nội dung, hai chế độ, overlay, quay màn hình

**Xong khi** bản Flatpak làm được mọi thứ bản hiện tại làm được. Đây là điều kiện để merge các nhánh trước đó.

**Kết quả (2026-12-30):** đạt, trong máy ảo Fedora 44 với GNOME 50.7, vẽ bằng CPU.
- Bốn loại nội dung, mỗi loại ở cả hai chế độ. Overlay bằng Shift+Tab: đổi chế độ giữa game, mở trình duyệt đè lên game, thoát. Quay màn hình có tiếng.
- Lần chạy đầu tự tải đủ emulator và trình duyệt. Flycast chạy như một chương trình riêng. Chương trình của hệ thống, cả loại chỉ biết X11, chạy được từ trong Flatpak.
- **Lỗi tìm được và đã sửa:** khi không có card đồ hoạ, phim 1920×1080 mất khoảng nửa số hình. So với bản `main` hiện tại thì đây là lỗi mới. Trong cùng bài đo, trước và sau khi sửa: trang trí 149 → 247 khung, toàn màn hình 182 → 255 khung, mpv từ khoảng 400% xuống 46–74% CPU.
- **Chưa thử:** GNOME trên máy thật với card đồ hoạ thật, hai màn hình, ghép Bluetooth.

### Giai đoạn 1: `.img` khởi động thẳng vào Credenza
- [ ] 1.1 `packaging/image/`: cấu hình mkosi và script dựng trong container
- [ ] 1.2 Người dùng, tự đăng nhập, tự mở Credenza, luật polkit
- [ ] 1.3 Dựng RetroArch trên Fedora thay vì trên runtime của Flatpak
- [ ] 1.4 Bỏ gói thừa: tìm xem ai kéo theo `gtk3`, `flite`, `iso-codes`, `python3-libs` và có bỏ được không
- [ ] 1.5 `scripts/vm`: khởi động máy ảo bằng UEFI từ `.img`
- [ ] 1.6 Codec: H.264, H.265, AV1 phát được bằng gói nào của Fedora
  - AV1 và VP9 có sẵn. **H.265 không có** trong `ffmpeg` của Fedora.
  - **H.264 không được đóng sẵn.** Fedora giải mã bằng `openh264` của Cisco, mà Cisco chỉ trả phí bằng sáng chế cho bản do chính máy người dùng tải từ Cisco. Trong image chỉ có gói rỗng `noopenh264`.
  - Vậy phim H.264 chỉ phát được sau khi máy đã tải codec, xem 2.5.
- [ ] 1.7 Các emulator tải về ở lần đầu (ADR-0078) có chạy khi không có X11 không
- [ ] 1.8 Secure Boot: khởi động được khi đang bật không, bằng shim của Fedora

**Thử:** ghi vào ổ ảo 16 GB và 64 GB, từ ổ SATA, NVMe và USB. Đo thời gian từ lúc bật tới Home, RAM lúc rảnh, dung lượng.
**Xong khi** ghi file vào một ổ trống, bật máy là thấy Home, chơi được cả bốn loại nội dung, và file nén dưới 1,2 GB.

### Giai đoạn 2: lần chạy đầu
- [ ] 2.1 Chuỗi trang: ngôn ngữ, bàn phím, mạng, múi giờ, màn hình, âm thanh. Dùng lại các trang của *Settings*, chỉ thêm múi giờ
- [ ] 2.2 Đi hết được bằng tay cầm, bỏ qua được từng trang
- [ ] 2.3 USB và ổ ngoài tự gắn bằng `udisks2`, chép game và phim vào máy bằng *Files*, rút ra an toàn
- [ ] 2.5 Codec tự tải ở lần đầu có mạng, bằng một service riêng chạy root: `openh264` từ kho của Cisco. H.265 cần `libavcodec-freeworld` của RPM Fusion: **người bảo trì quyết định trước khi phát hành**, vì liên quan bằng sáng chế
- [ ] 2.4 Trang *Hardware*: cái gì chạy, cái gì thiếu driver, bằng lời dễ hiểu

**Xong khi** một người chỉ có tay cầm đi từ máy mới tới lúc chơi một game chép từ USB.

### Giai đoạn 3: cập nhật và phát hành
- [ ] 3.1 Gói RPM và kho có chữ ký
- [ ] 3.2 *Settings*: tìm bản mới, tải, cài khi khởi động lại; snapshot và quay về bản trước
- [ ] 3.3 CI: tag phiên bản dựng ra Flatpak, RPM và `.img` nén, kèm checksum
- [ ] 3.4 Nhận diện: thay logo và gói nhận diện của Fedora theo luật thương hiệu, tệp giấy phép của các gói đi kèm
- [ ] 3.5 Hướng dẫn ghi `.img` từ Windows, macOS và Linux, cảnh báo rõ là **xoá sạch ổ**

**Xong khi** một bản cập nhật cố tình làm hỏng vẫn quay về được bằng tay cầm.

### Giai đoạn 4: máy thật
Người duy trì thử, vì mọi giai đoạn trên chỉ chạy trong máy ảo. Ít nhất một máy Intel và một máy AMD: hình, tiếng qua HDMI, Wi-Fi, Bluetooth, tay cầm, tắt và bật.

### Giai đoạn 5: tự quét và cài driver NVIDIA (sau bản đầu)
- [ ] 5.1 Quét card: hàm thuần trên một thư mục, test bằng thư mục giả của máy Intel, AMD, NVIDIA và máy có hai card
- [ ] 5.2 `credenza-drivers.service` và luật polkit
- [ ] 5.3 Màn hình tiến độ; không có mạng, mất mạng giữa chừng, hết chỗ, tắt máy giữa chừng: máy vẫn dùng được
- [ ] 5.4 Module khớp từng bản kernel, card mới và cũ cần nhánh driver khác nhau, Secure Boot đòi nạp khoá bằng tay

Phải có card thật để thử, nên cần người duy trì và một kế hoạch chi tiết riêng.

### Điều kiện chung
- [ ] `cargo fmt`, `clippy -D warnings` và test sạch
- [ ] Bản Flatpak vẫn dựng và chạy được
- [ ] Dung lượng image được ghi lại sau mỗi giai đoạn
- [ ] Có ADR (từ 0098), tài liệu đã sửa, ghi rõ phần chưa thử

## 6. Luật và tài liệu phải đổi

| Chỗ | Đổi thành |
|---|---|
| `AGENT.md`, luật 1 | Bản `.img`: ta phát hành cả hệ thống, nhưng chỉ những gì Credenza cần |
| ADR-0043 | Thêm cách phát hành thứ hai bên cạnh Flatpak |
| `docs/CONSOLE.md` | Tách phần cho người dùng `.img` và phần chạy tay trên Fedora |
| Mới: `docs/IMAGE.md` | Ghi image, lần chạy đầu, cập nhật, quay về |
| `DEVELOPMENT.md` | Cách dựng và thử image |

## 7. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| **Codec.** Fedora thiếu một số giải mã vì bằng sáng chế. Phát hành kèm bản của RPM Fusion có thể vướng pháp lý | Biết rõ thiếu gì ở 1.6, người duy trì quyết trước 3.3 |
| **Ghi nhầm ổ, mất dữ liệu.** Không có trình cài đặt nên không có bước hỏi lại | Hướng dẫn 3.5; công cụ ghi phổ biến đều hỏi trước |
| **Ổ gắn liền trong máy** không ghi được khi đang chạy từ chính nó | Hướng dẫn khởi động từ một USB Linux bất kỳ, hoặc chạy luôn Credenza từ USB |
| **Máy NVIDIA ở bản đầu:** độ phân giải cố định, vẽ bằng CPU | Ghi rõ là chưa hỗ trợ, tới giai đoạn 5 |
| **Máy chỉ có BIOS** không có hình khi thiếu driver | Chỉ hỗ trợ UEFI, ghi rõ |
| **Phần mềm chỉ biết X11** không hiện | Xem ở 1.7; Xwayland là việc riêng |
| **Trách nhiệm mới:** vá lỗi bảo mật, lên Fedora mới mỗi năm | Lấy thẳng từ kho Fedora, không tự giữ bản vá |
