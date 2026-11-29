use gtk::glib;
// Los mosaicos JPEG se decodifican en el trabajador sin iniciar un proceso por imagen.
pub fn jpeg(bytes: &[u8]) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_max_decoding_buffer_size(64 * 1024 * 1024);
    let pixels = decoder.decode().ok()?;
    let info = decoder.info()?;
    if info.pixel_format != jpeg_decoder::PixelFormat::RGB24 {
        return None;
    }
    Some(gtk::gdk_pixbuf::Pixbuf::from_bytes(
        &glib::Bytes::from_owned(pixels),
        gtk::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        info.width as i32,
        info.height as i32,
        info.width as i32 * 3,
    ))
}
