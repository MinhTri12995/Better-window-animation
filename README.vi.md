# Lumen: Better window animation

[English](README.md) · **Tiếng Việt**

Biến màn hình Windows 11 thành giao diện kiểu macOS, kèm bộ dọn RAM tự động. Viết bằng Rust, chỉ một file exe khoảng 1,5 MB, không cần cài thêm gì.

## Có gì bên trong

- **Dock**: phóng to icon theo chuột, kéo thả để sắp xếp, tự ẩn khi làm việc và hiện lại khi đưa chuột xuống đáy màn hình.
- **Hiệu ứng ẩn và mở lại**: cửa sổ bay vào icon của nó trên dock. Khi mở lại, hình chụp của cửa sổ bay ra ngay và che đến khi app vẽ xong. Hình chỉ nằm trong RAM, không ghi ra ổ đĩa.
- **Tắt app chậm và êm**: cửa sổ bạn đóng bằng nút X, Alt+F4 hoặc từ dock sẽ chìm xuống một chút rồi tan dần trong 0,6 giây. Phần ghép hình của Windows tự chạy chuyển động này nên app bận cũng không làm nó khựng. Tắt được trong mục Hiệu ứng.
- **Toàn cảnh cửa sổ**: Win+Tab, hoặc menu mặt trăng, cho mọi cửa sổ bay ra thành một lưới, hình trong đó vẫn đang chạy. Bấm hoặc dùng phím mũi tên và Enter để chuyển tới, Delete để đóng, Esc để thoát. Bấm icon trên dock của app đang ở trước mặt mà có nhiều cửa sổ thì chỉ hiện các cửa sổ của app đó. Muốn dùng bản của Windows thì tắt trong mục Hiệu ứng.
- **Theo Hz của màn hình**: chuyển động cùng tốc độ trên màn hình 60, 120, 144 hay 165 Hz.
- **Thanh menu**: tên app đang mở, RAM, CPU, clipboard, báo thức, âm lượng, mạng, pin, giờ. Ẩn hiện từng mục tuỳ ý.
- **Dynamic Island**: hiện ở giữa thanh menu khi có nhạc, kèm bìa và sóng nhạc theo màu bìa. Bấm vào để lùi bài, tạm dừng, qua bài.
- **Chế độ**, bấm một lần trong menu mặt trăng. *Xem phim*: màn hình không tắt, không thông báo, thanh menu và đảo lùi lại. *Chơi game*: thêm việc cho mọi hiệu ứng nghỉ, dọn RAM một lần rồi để yên cho game. *Học bài*: học 25 phút, nghỉ 5 phút, cứ bốn hiệp có một lần nghỉ dài; đảo đếm ngược và thông báo chỉ hiện lúc nghỉ. Tắt đi, hoặc sau tối đa sáu tiếng, mọi thứ trở lại như cũ.
- **Chế độ tự bật**: mở game thì tự vào *Chơi game*, xem phim toàn màn hình thì tự vào *Xem phim*, thoát ra thì tự tắt. *Chơi game* còn đóng các app không liên quan, giống như bạn bấm nút X, rồi mở lại ở dạng thu nhỏ khi chơi xong. Không gỡ cài đặt gì cả. Trình duyệt, trình soạn thảo, Office, launcher, app gọi thoại và app bạn đã giữ khỏi dọn RAM không bao giờ bị đóng. *Xem phim* đổi màn hình sang tông ấm như rạp rồi trả lại đúng màu cũ. Nếu Lumen nhận nhầm, bấm chuột phải app trên dock và chọn hoặc bỏ chọn *Đây là game*. Từng phần bật tắt được trong Cài đặt, mục Chế độ.
- **Bảng Chế độ và thống kê** trong menu mặt trăng: chỉnh tay màu phim (ấm, đậm, sáng cảnh tối) và thấy ngay trên màn hình, hẹn 30 đến 120 phút thì dừng phim rồi tắt màn hình, xem mỗi ngày đã học bao lâu so với mục tiêu và mỗi game chơi bao lâu trong 7 ngày. Các con số chỉ nằm trên máy bạn, giữ 60 ngày.
- **Trợ lý Lumen** ngay trong ô tìm app, dùng key xKiro của bạn. Tả app cần tìm ("app chỉnh ảnh") là nó chỉ ra app có trên máy; hỏi một câu là có câu trả lời tại chỗ. Dán ảnh bằng Ctrl+V hoặc chụp một vùng màn hình để hỏi về ảnh. Câu cần tin mới thì nó tra web và ghi nguồn, còn *Cần thêm thông tin* mở Google với đúng câu đó. Bấm Tab để hỏi.
- **Tập trung**: 30 phút không có thông báo của Windows, đếm ngược ngay trên đảo. Hết giờ thông báo tự bật lại, kể cả khi Lumen bị lỗi giữa chừng. Báo thức của bạn vẫn reo. App tự vẽ thông báo riêng thì không chặn được.
- **Clipboard**: Win+V mở lịch sử chữ, ảnh, liên kết và tệp. Tìm không cần dấu, ghim, bấm để dán. Bỏ qua mật khẩu mà app đánh dấu riêng tư. Lịch sử lưu trên máy có mã hoá.
- **Tác vụ**: CPU và RAM của từng app, đóng, tắt hẳn hoặc dọn riêng.
- **Nhiệt độ và tốc độ quạt**: bấm CPU để xem. Nhiệt độ lấy từ cảm biến của bo mạch qua Windows, card đồ hoạ rời thì qua driver của nó. Quạt tự đọc được trên laptop ASUS. Có sẵn đường đọc cho máy HP dòng doanh nghiệp, Dell có cài Dell Command Monitor, và mọi máy đang chạy LibreHardwareMonitor hoặc OpenHardwareMonitor, nhưng mới thử thật trên ASUS. Máy nào không cho đọc thì mục này không hiện.
- **Báo thức, nhắc hẹn, đếm ngược**: gõ một câu như "mai 9h họp nhóm" hay "20 phút nữa lấy đồ". Máy tắt thì không reo được, Lumen báo lại khi máy mở.
- **Bảng cài đặt**: chín trang, đổi gì thấy ngay.
- **Hai ngôn ngữ**: tiếng Việt và tiếng Anh, đổi ngay trong Cài đặt, mục Chung. Ô báo thức hiểu cả hai.
- **Menu mặt trăng**: tác vụ, báo thức, clipboard, cài đặt, khoá và tắt máy trong một bảng gọn.
- **Control Center**: Wi-Fi, Bluetooth, nền tối, nhạc đang phát, độ sáng, âm lượng và pin trong một bảng. Bấm Wi-Fi hoặc Bluetooth, ô nở ra thành danh sách mạng, thiết bị.
- **Lịch**: bấm vào giờ để xem lịch tháng kèm ngày âm và ngày lễ Việt Nam.
- **Launchpad**: mọi app trên một màn hình, xếp theo app hay dùng vào giờ này, theo nhóm do AI chia, hoặc A đến Z (phím Tab để đổi). Gõ để tìm, không cần dấu ("cai dat" ra "Cài đặt").
- **Bộ nhớ**: xem app nào ngốn RAM, dọn bằng một nút hoặc tự dọn khi vượt ngưỡng. Lần tự dọn nào ít hiệu quả thì lần sau tự giãn ra.
- **Tự chạy**: danh sách app mở cùng Windows, gạt để tắt. App 7 ngày không dùng được tự tắt khỏi danh sách này và chỉ chạy khi bạn mở.

## Dọn RAM hoạt động thế nào

Lumen yêu cầu các app nền đang rảnh trả lại phần bộ nhớ chúng không dùng tới. Nó không đụng vào app đang mở trước mặt, app đang bận, app bạn đã chọn giữ, hay các phần của Windows. Con số hiển thị là lượng RAM trống cả máy tăng thêm, đo lại sau 20 giây khi các app đã lấy lại phần chúng cần.

"Dọn sâu" xoá thêm phần bộ nhớ đệm ít giá trị nhất của Windows, nên Windows sẽ hỏi quyền quản trị mỗi lần.

Việc tắt tự chạy dùng đúng công tắc của Task Manager, bật lại lúc nào cũng được. Bộ gõ, VPN, bảo mật, driver, đồng bộ và trình cập nhật không bao giờ bị tự tắt. Mọi dữ liệu nằm lại trên máy.

**App tài chính và bảo mật.** Lumen nhận ra ngân hàng, ví, chứng khoán, diệt virus, VPN, quản lý mật khẩu và mã xác thực theo tên, ngay trên máy. Lumen không tự đóng, không dọn RAM của chúng, không giữ hình cửa sổ, không ghi những gì sao chép từ chúng vào lịch sử clipboard và không gửi tên chúng cho AI. Tab ngân hàng trong trình duyệt cũng không bị giữ hình nếu tiêu đề cho biết. App nào Lumen nhận sai hoặc bỏ sót thì bấm chuột phải trên dock, chọn *App tài chính, bảo mật*. Một app lạ mà Lumen chưa nhận ra vẫn có thể bị gửi tên một lần khi hỏi AI.

**Nhóm AI (mặc định tắt).** Lumen không gửi gì ra ngoài cho tới khi bạn tự dán key [xKiro](https://docs.xkiro.com) trong Cài đặt, mục Sắp xếp app, rồi bấm Phân tích. Mỗi lần bấm, Lumen gửi một lần tên các app và số lần dùng theo buổi. Không gửi tiêu đề cửa sổ, tệp hay thông tin về bạn. Key được mã hoá theo tài khoản Windows và chỉ gửi tới đúng địa chỉ đó. `ai_url` và `ai_model` trong file cài đặt nhận mọi dịch vụ https tương thích OpenAI.

**AI cho chế độ (mặc định tắt, dùng chung key).** Khi bật *Nhờ AI nhận diện* trong Cài đặt, mục Chế độ, Lumen gửi tên app và tên file của những app đang mở mà nó chưa biết, mỗi app một lần, để biết đâu là game và app nào đóng được. Khi bắt đầu xem phim, Lumen gửi tiêu đề của đúng cửa sổ đó để chọn màu hợp với phim. Xem trong trình duyệt thì đó là tiêu đề của tab. Tắt đi thì Lumen chỉ dùng danh sách có sẵn.

**Trợ lý (dùng chung key).** Đang gõ thì không gửi gì. Khi bấm Hỏi, Lumen gửi câu hỏi, tên các app đã cài, ngày giờ và ảnh nếu bạn có thêm. Câu cần thông tin trong ngày được gửi lần thứ hai kèm tra web. Lumen dừng tra web sau khoảng 17 lượt trong 24 giờ, dưới mức 20 lượt xKiro cho miễn phí, và không bao giờ dùng phần nghiên cứu sâu có tính tiền của xKiro. Model đang chọn bị lỗi thì Lumen thử thêm tối đa hai model miễn phí. Tắt được trong Cài đặt, mục Sắp xếp app.

## Cài đặt

**[Tải Lumen-Setup.exe](https://github.com/MinhTri12995/Better-window-animation/releases/latest/download/Lumen-Setup.exe)** rồi mở lên là xong. Lumen cài cho người dùng hiện tại, không cần quyền quản trị, tự chạy cùng Windows và ẩn taskbar của Windows trong lúc chạy. Muốn gỡ thì vào Cài đặt Windows, mục Ứng dụng.

File chưa có chữ ký số nên lần đầu Windows có thể hiện "Windows đã bảo vệ PC của bạn". Mỗi bản phát hành có ghi mã SHA-256 để bạn đối chiếu, hoặc bạn tự build theo phần bên dưới.

Dùng từ terminal:

```powershell
lumen.exe --install     # cài
lumen.exe --uninstall   # gỡ
lumen.exe --quit        # thoát, trả lại taskbar của Windows
lumen.exe --restore     # hiện lại taskbar nếu có sự cố
```

Bấm biểu tượng trăng ở góc trái rồi chọn "Cài đặt Lumen", hoặc sửa `%LOCALAPPDATA%\Lumen\config.txt`.

## Tự build

Cần Rust với toolchain `x86_64-pc-windows-gnu`, thêm `windres` để có icon.

```powershell
cargo test
cargo build --release
```

## Mã nguồn

| File | Nhiệm vụ |
| --- | --- |
| `main.rs` | vòng lặp chính, sự kiện, menu |
| `gfx.rs` | vẽ bằng Windows.UI.Composition và Direct2D |
| `habit.rs`, `ai.rs` | đếm app hay dùng, nhóm AI |
| `sense.rs`, `color.rs` | nhận loại app, màu màn hình khi xem phim |
| `ask.rs`, `help.rs` | trợ lý: hỏi đáp, ô hiển thị |
| `view.rs` | toàn cảnh cửa sổ |
| `modes.rs`, `times.rs` | bảng chế độ, đếm giờ học và giờ chơi |
| `dock.rs`, `bar.rs`, `pad.rs`, `panel.rs` | dock, thanh menu, Launchpad, thẻ bộ nhớ |
| `card.rs`, `control.rs`, `calendar.rs` | khung chung của các bảng, Control Center, lịch âm dương |
| `clip.rs`, `clips.rs` | lịch sử clipboard và bảng của nó |
| `island.rs`, `music.rs`, `focus.rs` | Dynamic Island, nhạc đang phát, giờ tập trung |
| `fan.rs` | nhiệt độ và tốc độ quạt, theo từng hãng |
| `tasks.rs`, `rows.rs` | trình quản lý tác vụ, danh sách có chuyển động |
| `alarm.rs`, `bells.rs` | báo thức: hiểu câu gõ vào, hẹn giờ; bảng và thông báo |
| `prefs.rs`, `menu.rs` | bảng cài đặt, menu mặt trăng và menu chuột phải |
| `lang.rs` | tiếng Việt và tiếng Anh, đứng cạnh nhau trong mã nguồn |
| `device.rs` | Wi-Fi, Bluetooth, độ sáng, nền tối, nhạc |
| `net.rs` | danh sách mạng Wi-Fi và thiết bị Bluetooth |
| `genie.rs`, `flight.rs`, `bye.rs`, `shot.rs` | cửa sổ bay vào dock, bay ra lại, tan dần khi tắt, và hình chụp cho lúc bay ra |
| `motion.rs` | lò xo và nhịp khung hình, không phụ thuộc Hz |
| `ram.rs` | đo và dọn bộ nhớ |
| `startup.rs` | app tự chạy và theo dõi app ít dùng |
| `sys.rs` | mọi thứ hỏi Windows: cửa sổ, icon, taskbar, pin, âm thanh |
| `install.rs`, `config.rs` | cài đặt, gỡ, file cấu hình |

Lumen vẽ bằng CPU nên không đánh thức card đồ hoạ rời. Một tiến trình nhỏ đi kèm sẽ trả lại taskbar của Windows nếu Lumen gặp sự cố.

## Góp ý

Bạn thấy gì ổn, gì chưa ổn, thiếu gì thì viết trong [Issues](https://github.com/MinhTri12995/Better-window-animation/issues), và cứ chia sẻ Lumen cho mọi người. Dự án không nhận đóng góp code (pull request). Bạn vẫn được tự sửa bản của mình.

## Ai làm

TriNguyen lên ý tưởng, quyết định và dùng thử hằng ngày. Claude viết mã và kiểm thử. Hai bên làm cùng nhau từ dòng đầu tiên.

Giấy phép [MIT](LICENSE): dùng, sửa, chia sẻ thoải mái, chỉ cần giữ lại phần ghi tên.
