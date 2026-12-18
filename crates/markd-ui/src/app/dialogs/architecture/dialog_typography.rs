use super::*;

impl ArchitectureDialog {
    /// 字体与段落组合盒子：上排基础格式，下排文本样式。
    pub(crate) fn draw_typography_box(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        use markd_ui_architecture::{ListStyle, TextAlignH, TextAlignV, TextWarp};

        let first = self
            .selected_style_nodes()
            .first()
            .and_then(|id| self.graph.node(*id))
            .cloned();
        let accent = style.selection;
        let menu_fg = ui.visuals().widgets.active.fg_stroke.color;
        let fonts = [
            "阿里巴巴普惠体",
            "思源黑体",
            "思源宋体",
            "思源等宽",
            "阿里普惠体3",
            "鸿蒙黑体",
            "MiSans",
            "OPPO Sans",
            "霞鹜文楷",
            "站酷快乐体",
            "站酷高端黑",
            "得意黑",
            "庞门正道标题体",
            "HarmonyOS Sans",
            "钉钉进步体",
            "抖音美好体",
            "未来荧黑",
            "优设标题黑",
            "优设标题圆",
            "站酷文艺体",
            "站酷庆科黄油体",
            "站酷小薇LOGO体",
            "仓耳渔阳体",
            "荆南麦圆体",
            "阿里妈妈东方大楷",
            "霞鹜臻楷",
            "更纱黑体",
            "一点明体",
            "汇文明朝体",
            "朱雀仿宋",
            "等宽字体",
            "衬线字体",
        ];
        let mut family = first
            .as_ref()
            .and_then(|n| n.style.font_family.clone())
            .unwrap_or_else(|| "阿里巴巴普惠体".to_string());
        let family_before = family.clone();
        let family_label = family.clone();
        let mut font_size = first
            .as_ref()
            .and_then(|n| n.style.font_size)
            .unwrap_or(style.font_size);
        let size_before = font_size;
        let mut color = first
            .as_ref()
            .and_then(|n| n.style.text_color)
            .unwrap_or(style.text);
        let color_before = color;
        let mut bold = first.as_ref().and_then(|n| n.style.bold).unwrap_or(false);
        let bold_before = bold;
        let mut italic = first.as_ref().and_then(|n| n.style.italic).unwrap_or(false);
        let italic_before = italic;
        let mut underline = first
            .as_ref()
            .and_then(|n| n.style.underline)
            .unwrap_or(false);
        let underline_before = underline;
        let mut strike = first
            .as_ref()
            .and_then(|n| n.style.strikethrough)
            .unwrap_or(false);
        let strike_before = strike;
        let mut sup = first
            .as_ref()
            .and_then(|n| n.style.superscript)
            .unwrap_or(false);
        let sup_before = sup;
        let mut sub = first
            .as_ref()
            .and_then(|n| n.style.subscript)
            .unwrap_or(false);
        let sub_before = sub;
        let mut line_height = first
            .as_ref()
            .and_then(|n| n.style.line_height)
            .unwrap_or(1.25);
        let line_before = line_height;
        let mut letter_spacing = first
            .as_ref()
            .and_then(|n| n.style.letter_spacing)
            .unwrap_or(0.0);
        let spacing_before = letter_spacing;
        let mut list_style = first
            .as_ref()
            .and_then(|n| n.style.list_style)
            .unwrap_or(ListStyle::None);
        let list_before = list_style;
        let mut warp = first
            .as_ref()
            .and_then(|n| n.style.text_warp)
            .unwrap_or(TextWarp::None);
        let warp_before = warp;
        let align_labels = [
            TextAlignH::Left.label(),
            TextAlignH::Center.label(),
            TextAlignH::Right.label(),
            TextAlignV::Top.label(),
            TextAlignV::Center.label(),
            TextAlignV::Bottom.label(),
        ];
        let current_align = first.as_ref().and_then(|n| {
            n.style
                .h_align
                .map(TextAlignH::label)
                .or_else(|| n.style.v_align.map(TextAlignV::label))
        });
        let mut align = 0usize;
        if let Some(current) = current_align {
            if let Some(i) = align_labels.iter().position(|v| *v == current) {
                align = i;
            }
        }
        let align_before = align;
        let mut size_delta = 0i32;

        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(TYPO_BOX_W, TYPO_BOX_H), egui::Sense::hover());
        let visuals = ui.visuals();
        let painter = ui.painter();
        painter.rect_filled(rect, 6.0, visuals.widgets.inactive.bg_fill);
        painter.rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );
        let mut box_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink(10.0))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        box_ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        box_ui.add_space(4.0);
        box_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
            mini_split_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_family",
                family_label.as_str(),
                "字体类型",
                egui::vec2(TYPO_FAMILY_W, 24.0),
                menu_fg,
                TYPO_FAMILY_BG,
                12.5,
                |ui| {
                    ui.set_width(TYPO_FAMILY_W);
                    for name in fonts {
                        ui.selectable_value(&mut family, name.to_string(), name);
                    }
                },
            );
            mini_split_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_size",
                &format!("{}", font_size.round() as i32),
                "字号",
                egui::vec2(66.0, 24.0),
                menu_fg,
                TYPO_TILE_BG,
                11.0,
                |ui| {
                    for size in [13.0_f32, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0] {
                        ui.selectable_value(&mut font_size, size, format!("{}px", size as i32));
                    }
                },
            );
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::FontSmaller,
                "缩小字号",
                false,
                accent,
            )
            .clicked()
            {
                size_delta -= 1;
            }
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::FontLarger,
                "放大字号",
                false,
                accent,
            )
            .clicked()
            {
                size_delta += 1;
            }
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_align",
                "arch:align-left",
                "对齐方式",
                egui::vec2(36.0, 24.0),
                menu_fg,
                TYPO_FAMILY_BG,
                TYPO_ALIGN_ACTIVE,
                |ui| {
                    for (i, label) in align_labels.iter().enumerate() {
                        ui.selectable_value(&mut align, i, *label);
                    }
                },
            );
        });
        box_ui.add_space(4.0);
        box_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::Bold,
                "加粗",
                bold,
                accent,
            )
            .clicked()
            {
                bold = !bold;
            }
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::Italic,
                "斜体",
                italic,
                accent,
            )
            .clicked()
            {
                italic = !italic;
            }
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::Underline,
                "下划线",
                underline,
                accent,
            )
            .clicked()
            {
                underline = !underline;
            }
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::Strikethrough,
                "删除线",
                strike,
                accent,
            )
            .clicked()
            {
                strike = !strike;
            }
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::Superscript,
                "上标",
                sup,
                accent,
            )
            .clicked()
            {
                sup = !sup;
            }
            if mini_style_button(
                ui,
                &mut self.icon_cache,
                TextStyleIcon::Subscript,
                "下标",
                sub,
                accent,
            )
            .clicked()
            {
                sub = !sub;
            }
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_spacing",
                "arch:line-height",
                "间距",
                egui::vec2(36.0, 24.0),
                menu_fg,
                TYPO_TILE_BG,
                TYPO_TILE_ACTIVE,
                |ui| {
                    ui.set_width(220.0);
                    ui.label("行间距");
                    let mut percent = line_height * 100.0;
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut percent, 80.0..=300.0).suffix("%"));
                        ui.add(egui::DragValue::new(&mut percent).speed(1.0).suffix("%"));
                    });
                    line_height = (percent / 100.0).clamp(0.8, 3.0);
                    ui.separator();
                    ui.label("字间距");
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut letter_spacing, -5.0..=20.0).suffix("px"));
                        ui.add(
                            egui::DragValue::new(&mut letter_spacing)
                                .speed(0.1)
                                .suffix("px"),
                        );
                    });
                },
            );
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_list",
                "arch:list-unordered",
                "引用",
                egui::vec2(36.0, 24.0),
                menu_fg,
                TYPO_TILE_BG,
                TYPO_TILE_ACTIVE,
                |ui| {
                    ui.set_width(220.0);
                    ui.label("形状符号");
                    for value in [
                        ListStyle::None,
                        ListStyle::Bullet,
                        ListStyle::CircleBullet,
                        ListStyle::SquareBullet,
                    ] {
                        ui.selectable_value(&mut list_style, value, value.label());
                    }
                    ui.separator();
                    ui.label("数字符号");
                    for value in [
                        ListStyle::DecimalDot,
                        ListStyle::DecimalParen,
                        ListStyle::DecimalRightParen,
                        ListStyle::UpperRomanDot,
                        ListStyle::UpperRomanParen,
                        ListStyle::UpperRomanRightParen,
                        ListStyle::LowerRomanDot,
                        ListStyle::LowerRomanParen,
                        ListStyle::LowerRomanRightParen,
                    ] {
                        ui.selectable_value(&mut list_style, value, value.label());
                    }
                    ui.separator();
                    ui.label("字母符号");
                    for value in [
                        ListStyle::UpperLetterDot,
                        ListStyle::UpperLetterParen,
                        ListStyle::UpperLetterRightParen,
                        ListStyle::LowerLetterDot,
                        ListStyle::LowerLetterParen,
                        ListStyle::LowerLetterRightParen,
                    ] {
                        ui.selectable_value(&mut list_style, value, value.label());
                    }
                },
            );
            mini_font_color_button(
                ui,
                &mut self.icon_cache,
                "typo_color",
                color,
                egui::vec2(32.0, 24.0),
                menu_fg,
                |ui| font_color_picker(ui, &mut color, &mut self.recent_colors),
            );
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_warp",
                "arch:text-spacing",
                "文本方向",
                egui::vec2(32.0, 24.0),
                menu_fg,
                TYPO_FAMILY_BG,
                TYPO_ALIGN_ACTIVE,
                |ui| {
                    ui.set_width(220.0);
                    for value in TextWarp::all() {
                        ui.selectable_value(&mut warp, value, value.label());
                    }
                },
            );
        });

        if family != family_before {
            self.apply_text_style(|s| s.font_family = Some(family));
        }
        if font_size != size_before {
            self.apply_text_style(|s| s.font_size = Some(font_size));
        }
        if size_delta != 0 {
            let next = (font_size + size_delta as f32).clamp(8.0, 72.0);
            self.apply_text_style(|s| s.font_size = Some(next));
        }
        if color != color_before {
            self.apply_text_style(|s| s.text_color = Some(color));
        }
        if bold != bold_before {
            self.apply_text_style(|s| s.bold = Some(bold));
        }
        if italic != italic_before {
            self.apply_text_style(|s| s.italic = Some(italic));
        }
        if underline != underline_before {
            self.apply_text_style(|s| s.underline = Some(underline));
        }
        if strike != strike_before {
            self.apply_text_style(|s| s.strikethrough = Some(strike));
        }
        if sup != sup_before {
            self.apply_text_style(|s| s.superscript = Some(sup));
        }
        if sub != sub_before {
            self.apply_text_style(|s| s.subscript = Some(sub));
        }
        if line_height != line_before {
            self.apply_text_style(|s| s.line_height = Some(line_height));
        }
        if letter_spacing != spacing_before {
            self.apply_text_style(|s| s.letter_spacing = Some(letter_spacing));
        }
        if list_style != list_before {
            self.apply_text_style(|s| s.list_style = Some(list_style));
        }
        if warp != warp_before {
            self.apply_text_style(|s| s.text_warp = Some(warp));
        }
        if align != align_before {
            match align {
                0 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Left)),
                1 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Center)),
                2 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Right)),
                3 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Top)),
                4 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Center)),
                _ => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Bottom)),
            }
        }
    }

    /// 开始页的文本样式条：字体、字号、粗斜下划线、颜色、方向、对齐、行高。
    #[allow(dead_code)]
    pub(crate) fn draw_text_style_controls(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        use markd_ui_architecture::{ListStyle, TextAlignH, TextAlignV, TextDirection, TextWarp};

        let first = self
            .selected_style_nodes()
            .first()
            .and_then(|id| self.graph.node(*id))
            .cloned();
        let fonts = [
            "思源黑体",
            "思源宋体",
            "思源等宽",
            "阿里普惠体",
            "阿里普惠体3",
            "鸿蒙黑体",
            "MiSans",
            "OPPO Sans",
            "霞鹜文楷",
            "站酷快乐体",
            "站酷高端黑",
            "得意黑",
            "庞门正道标题体",
            "HarmonyOS Sans",
            "钉钉进步体",
            "抖音美好体",
            "未来荧黑",
            "优设标题黑",
            "优设标题圆",
            "站酷文艺体",
            "站酷庆科黄油体",
            "站酷小薇LOGO体",
            "仓耳渔阳体",
            "荆南麦圆体",
            "阿里妈妈东方大楷",
            "霞鹜臻楷",
            "更纱黑体",
            "一点明体",
            "汇文明朝体",
            "朱雀仿宋",
            "等宽字体",
            "衬线字体",
        ];
        let accent = style.selection;

        let mut family = first
            .as_ref()
            .and_then(|n| n.style.font_family.clone())
            .unwrap_or_else(|| "思源黑体".to_string());
        let family_before = family.clone();

        let mut font_size = first
            .as_ref()
            .and_then(|n| n.style.font_size)
            .unwrap_or(style.font_size);
        let size_before = font_size;

        let mut color = first
            .as_ref()
            .and_then(|n| n.style.text_color)
            .unwrap_or(style.text);
        let color_before = color;

        let mut direction = first
            .as_ref()
            .and_then(|n| n.style.text_direction)
            .unwrap_or(TextDirection::Horizontal);
        let direction_before = direction;

        let align_labels = [
            TextAlignH::Left.label(),
            TextAlignH::Center.label(),
            TextAlignH::Right.label(),
            TextAlignV::Top.label(),
            TextAlignV::Center.label(),
            TextAlignV::Bottom.label(),
        ];
        let current_align = first.as_ref().and_then(|n| {
            n.style
                .h_align
                .map(TextAlignH::label)
                .or_else(|| n.style.v_align.map(TextAlignV::label))
        });
        let mut align = 0usize;
        if let Some(current) = current_align {
            if let Some(i) = align_labels.iter().position(|v| *v == current) {
                align = i;
            }
        }
        let align_before = align;

        let mut line_height = first
            .as_ref()
            .and_then(|n| n.style.line_height)
            .unwrap_or(1.25);
        let line_before = line_height;
        let mut letter_spacing = first
            .as_ref()
            .and_then(|n| n.style.letter_spacing)
            .unwrap_or(0.0);
        let spacing_before = letter_spacing;
        let mut list_style = first
            .as_ref()
            .and_then(|n| n.style.list_style)
            .unwrap_or(ListStyle::None);
        let list_before = list_style;
        let mut warp = first
            .as_ref()
            .and_then(|n| n.style.text_warp)
            .unwrap_or(TextWarp::None);
        let warp_before = warp;

        let bold = first.as_ref().and_then(|n| n.style.bold).unwrap_or(false);
        let italic = first.as_ref().and_then(|n| n.style.italic).unwrap_or(false);
        let underline = first
            .as_ref()
            .and_then(|n| n.style.underline)
            .unwrap_or(false);
        let strikethrough = first
            .as_ref()
            .and_then(|n| n.style.strikethrough)
            .unwrap_or(false);
        let superscript = first
            .as_ref()
            .and_then(|n| n.style.superscript)
            .unwrap_or(false);
        let subscript = first
            .as_ref()
            .and_then(|n| n.style.subscript)
            .unwrap_or(false);

        ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);

        style_menu_button(
            ui,
            TextStyleIcon::Font,
            short_font_label(&family),
            false,
            accent,
            "arch_font_family",
            |ui| {
                for name in fonts {
                    ui.selectable_value(&mut family, name.to_string(), name);
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Size,
            &format!("{}", font_size.round() as i32),
            false,
            accent,
            "arch_font_size",
            |ui| {
                for size in [13.0_f32, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0] {
                    ui.selectable_value(&mut font_size, size, format!("{}px", size as i32));
                }
            },
        );
        if style_toggle_button(ui, TextStyleIcon::Bold, "加粗", bold, accent).clicked() {
            self.apply_text_style(|s| s.bold = Some(!bold));
        }
        if style_toggle_button(ui, TextStyleIcon::Italic, "斜体", italic, accent).clicked() {
            self.apply_text_style(|s| s.italic = Some(!italic));
        }
        if style_toggle_button(ui, TextStyleIcon::Underline, "下划线", underline, accent).clicked()
        {
            self.apply_text_style(|s| s.underline = Some(!underline));
        }
        if style_toggle_button(
            ui,
            TextStyleIcon::Strikethrough,
            "删除线",
            strikethrough,
            accent,
        )
        .clicked()
        {
            self.apply_text_style(|s| s.strikethrough = Some(!strikethrough));
        }
        if style_toggle_button(ui, TextStyleIcon::Superscript, "上标", superscript, accent)
            .clicked()
        {
            self.apply_text_style(|s| s.superscript = Some(!superscript));
        }
        if style_toggle_button(ui, TextStyleIcon::Subscript, "下标", subscript, accent).clicked()
        {
            self.apply_text_style(|s| s.subscript = Some(!subscript));
        }
        style_menu_button(
            ui,
            TextStyleIcon::Color,
            "颜色",
            false,
            color,
            "arch_text_color",
            |ui| {
                ui.color_edit_button_srgba(&mut color);
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Direction,
            match direction {
                TextDirection::Horizontal => "横向",
                TextDirection::VerticalLtr => "竖→",
                TextDirection::VerticalRtl => "竖←",
            },
            false,
            accent,
            "arch_text_direction",
            |ui| {
                for value in TextDirection::all() {
                    ui.selectable_value(&mut direction, value, value.label());
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Align,
            match align {
                0 => "左",
                1 => "居中",
                2 => "右",
                3 => "顶",
                4 => "垂中",
                _ => "底",
            },
            false,
            accent,
            "arch_text_align",
            |ui| {
                for (i, label) in align_labels.iter().enumerate() {
                    ui.selectable_value(&mut align, i, *label);
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::LineHeight,
            "间距",
            false,
            accent,
            "arch_spacing",
            |ui| {
                ui.set_width(260.0);
                ui.label("行间距");
                let mut percent = line_height * 100.0;
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut percent, 80.0..=300.0).suffix("%"));
                    ui.add(egui::DragValue::new(&mut percent).speed(1.0).suffix("%"));
                });
                line_height = (percent / 100.0).clamp(0.8, 3.0);
                ui.separator();
                ui.label("字间距");
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut letter_spacing, -5.0..=20.0).suffix("px"));
                    ui.add(
                        egui::DragValue::new(&mut letter_spacing)
                            .speed(0.1)
                            .suffix("px"),
                    );
                });
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Warp,
            "旋转",
            false,
            accent,
            "arch_text_warp",
            |ui| {
                for value in TextWarp::all() {
                    ui.selectable_value(&mut warp, value, value.label());
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::List,
            "引用",
            false,
            accent,
            "arch_list_style",
            |ui| {
                ui.set_width(260.0);
                ui.label("形状符号");
                for value in [
                    ListStyle::None,
                    ListStyle::Bullet,
                    ListStyle::CircleBullet,
                    ListStyle::SquareBullet,
                ] {
                    ui.selectable_value(&mut list_style, value, value.label());
                }
                ui.separator();
                ui.label("数字符号");
                for value in [
                    ListStyle::DecimalDot,
                    ListStyle::DecimalParen,
                    ListStyle::DecimalRightParen,
                    ListStyle::UpperRomanDot,
                    ListStyle::UpperRomanParen,
                    ListStyle::UpperRomanRightParen,
                    ListStyle::LowerRomanDot,
                    ListStyle::LowerRomanParen,
                    ListStyle::LowerRomanRightParen,
                ] {
                    ui.selectable_value(&mut list_style, value, value.label());
                }
                ui.separator();
                ui.label("字母符号");
                for value in [
                    ListStyle::UpperLetterDot,
                    ListStyle::UpperLetterParen,
                    ListStyle::UpperLetterRightParen,
                    ListStyle::LowerLetterDot,
                    ListStyle::LowerLetterParen,
                    ListStyle::LowerLetterRightParen,
                ] {
                    ui.selectable_value(&mut list_style, value, value.label());
                }
            },
        );
        if family != family_before {
            self.apply_text_style(|s| s.font_family = Some(family));
        }
        if font_size != size_before {
            self.apply_text_style(|s| s.font_size = Some(font_size));
        }
        if color != color_before {
            self.apply_text_style(|s| s.text_color = Some(color));
        }
        if direction != direction_before {
            self.apply_text_style(|s| s.text_direction = Some(direction));
        }
        if align != align_before {
            match align {
                0 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Left)),
                1 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Center)),
                2 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Right)),
                3 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Top)),
                4 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Center)),
                _ => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Bottom)),
            }
        }
        if line_height != line_before {
            self.apply_text_style(|s| s.line_height = Some(line_height));
        }
        if letter_spacing != spacing_before {
            self.apply_text_style(|s| s.letter_spacing = Some(letter_spacing));
        }
        if list_style != list_before {
            self.apply_text_style(|s| s.list_style = Some(list_style));
        }
        if warp != warp_before {
            self.apply_text_style(|s| s.text_warp = Some(warp));
        }
    }
}
