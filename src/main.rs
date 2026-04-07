//! This example shows how to use SPI (Serial Peripheral Interface) in the RP2350 chip.
//!
//! Example written for a display using the ST7789 chip. Possibly the Waveshare Pico-ResTouch
//! (https://www.waveshare.com/wiki/Pico-ResTouch-LCD-2.8)

#![no_std]
#![no_main]

use core::cell::RefCell;

use defmt::*;
use display_interface_spi::SPIInterface;
use embassy_embedded_hal::shared_bus::blocking::spi::SpiDeviceWithConfig;
use embassy_executor::Spawner;
use embassy_rp::clocks::ClockConfig;
use embassy_rp::config::Config;
use embassy_rp::gpio::{Level, Output};
use embassy_rp::{bind_interrupts, i2c, spi};
use embassy_rp::spi::{Blocking, Spi};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::blocking_mutex::Mutex;
use embassy_time::{Delay, Timer};
use embedded_graphics::image::{Image, ImageRawLE};
use embedded_graphics::mono_font::ascii::FONT_10X20;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyleBuilder, Rectangle};
use embedded_graphics::text::Text;
use mipidsi::models::ST7789;
use mipidsi::options::{ColorInversion, ColorOrder, HorizontalRefreshOrder, Orientation, Rotation};
use mipidsi::{Builder, Display};
use embedded_vintage_fonts::FONT_24X32;
use heapless::String;
use core::fmt::Write;
use embassy_rp::peripherals::{SPI1, TRNG};
use embedded_graphics::text::renderer::CharacterStyle;
use ina226::INA226;
use {defmt_rtt as _, panic_probe as _};


const DISPLAY_FREQ: u32 = 50_000_000;

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Config::default());
    info!("Hello World!");
    info!("clk_sys_freq: {}",embassy_rp::clocks::clk_sys_freq());
    info!("pll_sys_freq: {}",embassy_rp::clocks::pll_sys_freq());

    bind_interrupts!(struct Irqs {
    TRNG_IRQ => embassy_rp::trng::InterruptHandler<TRNG>;
});
    let mut trng=embassy_rp::trng::Trng::new(p.TRNG, Irqs, embassy_rp::trng::Config::default());
    let mut randomness = [0u8; 58];



    let bl = p.PIN_13;
    let rst = p.PIN_15;
    let display_cs = p.PIN_9;
    let dcx = p.PIN_8;
    let miso = p.PIN_12;
    let mosi = p.PIN_11;
    let clk = p.PIN_10;

    // create SPI
    let mut display_config = spi::Config::default();
    display_config.frequency = DISPLAY_FREQ;
    display_config.phase = spi::Phase::CaptureOnSecondTransition;
    display_config.polarity = spi::Polarity::IdleHigh;
    let spi: Spi<'_, _, Blocking> = Spi::new_blocking(p.SPI1, clk, mosi, miso, display_config.clone());
    let spi_bus: Mutex<NoopRawMutex, _> = Mutex::new(RefCell::new(spi));

    let display_spi = SpiDeviceWithConfig::new(&spi_bus, Output::new(display_cs, Level::High), display_config);


    let dcx = Output::new(dcx, Level::Low);
    let rst = Output::new(rst, Level::Low);
    // dcx: 0 = command, 1 = data

    // Enable LCD backlight
    let _bl = Output::new(bl, Level::High);

    // display interface abstraction from SPI and DC
    let di = SPIInterface::new(display_spi, dcx);

    // Define the display from the display interface and initialize it
    let mut display = Builder::new(ST7789, di)
        .color_order(ColorOrder::Rgb)
        .invert_colors(ColorInversion::Inverted)
        .display_size(172, 320)
        .reset_pin(rst)
        .orientation(Orientation::new().rotate(Rotation::Deg270))
        .display_offset(34,0)
        .init(&mut Delay)
        .unwrap();
    display.clear(Rgb565::WHITE).unwrap();
    // draw_lines(&mut display);

    let mut style = MonoTextStyle::new(&FONT_24X32, Rgb565::RED);
    style.set_background_color(Some(Rgb565::WHITE));

    let sda = p.PIN_4;
    let scl = p.PIN_5;

    info!("set up i2c ");
    let mut i2c = i2c::I2c::new_blocking(p.I2C0, scl, sda, i2c::Config::default());
    i2c.blocking_write(0x41u16, &[0xff]).expect("TODO: panic message");
    info!("set up i2c done");
    let mut ina226 = INA226::new(i2c, 0b1000000);
    let id = ina226.manufacturer_id().expect("id to be returned");
    info!("INA226 manufacturer id: {}", id);
    ina226
        .callibrate(0.005, 32.768)
        .expect("callibration works");

    let mut i:u32=0;
    let mut text: String<20> = String::new(); // 容量为4字符
    loop {

        // trng.fill_bytes(&mut randomness).await;
        // info!("Random u32 {}", trng.blocking_next_u32());

        if i>99 {i=0};
        {
            let err=core::write!(text, "{:02}", i);
            if let Err(e) = err {
                error!("Error writing to string");
            }
            Text::new(
                text.as_str(),
                Point::new(10, 32),
                style,
            ).draw(&mut display)
                .unwrap();
        }
        text.clear();
        let voltage = ina226
            .bus_voltage_millivolts()
            .expect("bus voltage to be returned");
        info!("Bus volt:{}mV", voltage);
        {

            core::write!(text, "B {:07.01} mv", voltage).unwrap();
            Text::new(
                text.as_str(),
                Point::new(10, 64),
                style,
            ).draw(&mut display)
                .unwrap();
        }
        text.clear();
        let ampere = ina226
            .current_amps()
            .expect("current to be returned").expect("No Current Data");
        info!("Current: {} A", ampere);
        {

            core::write!(text, "I {:07.03} A", ampere).unwrap();
            Text::new(
                text.as_str(),
                Point::new(10, 64+32),
                style,
            ).draw(&mut display)
                .unwrap();
        }
        text.clear();

        let power = ina226.power_watts().expect("power to be returned").unwrap();
        info!("Current:{}W", power);
        {

            core::write!(text, "P {:06.03} W", power).unwrap();
            Text::new(
                text.as_str(),
                Point::new(10, 128),
                style,
            ).draw(&mut display)
                .unwrap();
        }
        text.clear();


        i+=1;
        Timer::after_millis(1000).await;

    }
}


fn draw_lines(mut display: &mut Display<SPIInterface<SpiDeviceWithConfig<NoopRawMutex, Spi<SPI1, Blocking>, Output>, Output>, ST7789, Output>) {
    Line::new(Point::new(0, 0), Point::new(320, 172))
        .into_styled(PrimitiveStyleBuilder::new().stroke_color(Rgb565::BLUE).stroke_width(5).build())
        .draw(display)
        .unwrap();
    Line::new(Point::new(320, 0), Point::new(0, 172))
        .into_styled(PrimitiveStyleBuilder::new().stroke_color(Rgb565::BLUE).stroke_width(5).build())
        .draw(display)
        .unwrap();
}
