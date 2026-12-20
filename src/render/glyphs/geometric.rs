//! Outlines from the Noto Sans Symbols 2 Geometric Fallback source font.
//! See the source WOFF2 and SIL Open Font License in
//! assets/fonts/noto-sans-symbols-2-geometric-fallback.

/// A filled outline in font design units (1,000 units per em).
/// Coordinates start at the top-left of the outline's bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    pub advance: u16,
    pub width: u16,
    pub height: u16,
    pub path: &'static str,
}

impl Outline {
    /// Fits the source outline to its terminal cell, up to its natural em size.
    pub fn scale_to_fit(&self, width: f32, height: f32) -> f32 {
        const UNITS_PER_EM: f32 = 1000.0;
        (1.0 / UNITS_PER_EM)
            .min(width / f32::from(self.advance))
            .min(height / f32::from(self.height))
    }
}

/// Returns the built-in outline for a geometric character.
pub fn outline(ch: char) -> Option<Outline> {
    Some(match ch {
        '\u{25CD}' => Outline {
            advance: 894,
            width: 792,
            height: 792,
            path: "M394 792Q309 792 237.0 762.5Q165 733 112.0 679.5Q59 626 29.5 554.0Q0 482 0 397Q0 311 30.0 238.5Q60 166 113.5 112.5Q167 59 239.0 29.5Q311 0 394 0Q479 0 551.5 30.0Q624 60 678.0 114.0Q732 168 762.0 240.5Q792 313 792 397Q792 480 762.5 552.0Q733 624 679.5 678.0Q626 732 553.5 762.0Q481 792 394 792ZM364 715V77L306 88V706ZM425 715 483 706V88L425 77ZM245 681V111Q214 128 188 151V643Q202 652 216.5 661.5Q231 671 245 681ZM543 682 601 643V149L543 111ZM663 576Q716 499 716 397Q716 300 663 218ZM128 576V219Q77 297 77 397Q77 446 89.5 490.5Q102 535 128 576Z",
        },
        '\u{25FB}' => Outline {
            advance: 710,
            width: 608,
            height: 608,
            path: "M0 608V0H608V608ZM37 571H571V37H37Z",
        },
        '\u{25FC}' => Outline {
            advance: 710,
            width: 608,
            height: 608,
            path: "M0 608V0H608V608Z",
        },
        '\u{25FD}' => Outline {
            advance: 520,
            width: 418,
            height: 418,
            path: "M0 418V0H418V418ZM51 367H367V51H51Z",
        },
        '\u{25FE}' => Outline {
            advance: 520,
            width: 418,
            height: 418,
            path: "M0 418V0H418V418Z",
        },
        '\u{2756}' => Outline {
            advance: 1108,
            width: 1006,
            height: 1006,
            path: "M503 442 282 221 503 0 724 221ZM785 724 564 503 785 282 1006 503ZM221 724 0 503 221 282 442 503ZM503 1006 282 785 503 564 724 785Z",
        },
        '\u{29BF}' => Outline {
            advance: 894,
            width: 792,
            height: 792,
            path: "M396 792Q314 792 242.5 761.5Q171 731 116.5 676.5Q62 622 31.0 550.0Q0 478 0 396Q0 314 31.0 242.0Q62 170 116.5 115.5Q171 61 242.5 30.5Q314 0 396 0Q478 0 550.0 30.5Q622 61 676.5 115.5Q731 170 761.5 242.0Q792 314 792 396Q792 478 761.5 550.0Q731 622 676.5 676.5Q622 731 550.0 761.5Q478 792 396 792ZM396 723Q464 723 523.0 697.5Q582 672 627.0 627.0Q672 582 697.5 523.0Q723 464 723 396Q723 328 697.5 269.0Q672 210 627.0 165.0Q582 120 523.0 94.5Q464 69 396 69Q328 69 269.0 94.5Q210 120 165.0 165.0Q120 210 94.5 269.0Q69 328 69 396Q69 464 94.5 523.0Q120 582 165.0 627.0Q210 672 269.0 697.5Q328 723 396 723ZM396 601Q340 601 293.0 573.5Q246 546 218.5 499.0Q191 452 191 396Q191 339 218.5 292.5Q246 246 293.0 218.5Q340 191 396 191Q453 191 499.5 218.5Q546 246 573.5 292.5Q601 339 601 396Q601 452 573.5 499.0Q546 546 499.5 573.5Q453 601 396 601Z",
        },
        '\u{2B12}' => Outline {
            advance: 700,
            width: 598,
            height: 598,
            path: "M0 598V0H598V598ZM37 561H561V299H37Z",
        },
        '\u{2B13}' => Outline {
            advance: 700,
            width: 598,
            height: 598,
            path: "M0 598V0H598V598ZM37 299H561V37H37Z",
        },
        '\u{2B14}' => Outline {
            advance: 700,
            width: 598,
            height: 598,
            path: "M0 598V0H598V598ZM37 561H561L37 37Z",
        },
        '\u{2B15}' => Outline {
            advance: 700,
            width: 598,
            height: 598,
            path: "M0 598V0H598V598ZM561 561V37H37Z",
        },
        '\u{2B16}' => Outline {
            advance: 703,
            width: 601,
            height: 598,
            path: "M302 598 0 299 302 0 601 299ZM302 547 550 299 302 52Z",
        },
        '\u{2B17}' => Outline {
            advance: 703,
            width: 601,
            height: 598,
            path: "M302 598 0 299 302 0 601 299ZM302 547V52L55 299Z",
        },
        '\u{2B18}' => Outline {
            advance: 703,
            width: 601,
            height: 598,
            path: "M302 598 0 299 302 0 601 299ZM302 547 550 299H55Z",
        },
        '\u{2B19}' => Outline {
            advance: 703,
            width: 601,
            height: 598,
            path: "M302 598 0 299 302 0 601 299ZM55 299H550L302 52Z",
        },
        '\u{2B1A}' => Outline {
            advance: 846,
            width: 744,
            height: 744,
            path: "M32 66Q0 66 0 32Q0 0 32 0Q65 0 65 32Q65 66 32 66ZM711 66Q678 66 678 32Q678 0 711 0Q744 0 744 32Q744 66 711 66ZM574 66Q543 66 543 33Q543 0 574 0Q608 0 608 33Q608 66 574 66ZM438 66Q406 66 406 33Q406 0 438 0Q473 0 473 33Q473 66 438 66ZM304 66Q270 66 270 33Q270 0 304 0Q337 0 337 33Q337 66 304 66ZM169 66Q135 66 135 33Q135 0 169 0Q201 0 201 33Q201 66 169 66ZM32 201Q0 201 0 169Q0 136 32 136Q65 136 65 169Q65 201 32 201ZM711 201Q678 201 678 169Q678 136 711 136Q744 136 744 169Q744 201 711 201ZM32 338Q0 338 0 304Q0 271 32 271Q65 271 65 304Q65 338 32 338ZM711 338Q678 338 678 304Q678 271 711 271Q744 271 744 304Q744 338 711 338ZM32 473Q0 473 0 438Q0 406 32 406Q65 406 65 438Q65 473 32 473ZM711 473Q678 473 678 438Q678 406 711 406Q744 406 744 438Q744 473 711 473ZM711 608Q678 608 678 574Q678 543 711 543Q744 543 744 574Q744 608 711 608ZM32 608Q0 608 0 574Q0 543 32 543Q65 543 65 574Q65 608 32 608ZM438 744Q406 744 406 712Q406 678 438 678Q473 678 473 712Q473 744 438 744ZM574 744Q543 744 543 712Q543 678 574 678Q608 678 608 712Q608 744 574 744ZM711 744Q678 744 678 712Q678 678 711 678Q744 678 744 712Q744 744 711 744ZM304 744Q270 744 270 712Q270 678 304 678Q337 678 337 712Q337 744 304 744ZM169 744Q135 744 135 712Q135 678 169 678Q201 678 201 712Q201 744 169 744ZM32 744Q0 744 0 712Q0 678 32 678Q65 678 65 712Q65 744 32 744Z",
        },
        '\u{2B1B}' => Outline {
            advance: 1000,
            width: 776,
            height: 776,
            path: "M0 776V0H776V776Z",
        },
        '\u{2B1C}' => Outline {
            advance: 1000,
            width: 776,
            height: 776,
            path: "M0 776V0H776V776ZM58 718H718V58H58Z",
        },
        '\u{2B1D}' => Outline {
            advance: 284,
            width: 182,
            height: 182,
            path: "M0 182V0H182V182Z",
        },
        '\u{2B1E}' => Outline {
            advance: 284,
            width: 182,
            height: 182,
            path: "M0 182V0H182V182ZM37 145H145V37H37Z",
        },
        '\u{2B25}' => Outline {
            advance: 847,
            width: 745,
            height: 745,
            path: "M372 745 0 373 372 0 745 373Z",
        },
        '\u{2B26}' => Outline {
            advance: 847,
            width: 745,
            height: 745,
            path: "M373 745 0 372 373 0 745 372ZM373 653 653 372 373 92 92 372Z",
        },
        '\u{2B27}' => Outline {
            advance: 510,
            width: 408,
            height: 686,
            path: "M204 686 0 342 204 0 408 342Z",
        },
        '\u{2B28}' => Outline {
            advance: 510,
            width: 408,
            height: 686,
            path: "M204 686 0 342 204 0 408 342ZM204 592 352 342 204 94 56 342Z",
        },
        '\u{2B29}' => Outline {
            advance: 367,
            width: 265,
            height: 265,
            path: "M133 265 0 133 133 0 265 133Z",
        },
        '\u{2B2A}' => Outline {
            advance: 316,
            width: 214,
            height: 360,
            path: "M107 360 0 179 107 0 214 179Z",
        },
        '\u{2B2B}' => Outline {
            advance: 316,
            width: 214,
            height: 360,
            path: "M107 360 0 179 107 0 214 179ZM107 286 170 179 107 73 44 179Z",
        },
        _ => return None,
    })
}
