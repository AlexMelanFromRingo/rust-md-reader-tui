use anyhow::{Context, Result};
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use pulldown_cmark::{Event as MdEvent, Parser, Tag, HeadingLevel};
use ratatui::{
    backend::{Backend, CrosstermBackend},
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};
use std::{
    env, fs,
    io::{self, Stdout},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

enum AppMode {
    FileList,
    ViewingFile,
}

struct App {
    mode: AppMode,
    files: Vec<PathBuf>,
    list_state: ListState,
    current_content: Vec<Line<'static>>,
    scroll: u16,
    max_scroll: u16,
    last_key_press: Instant,
    key_delay: Duration,
}

impl App {
    fn new(directory: &Path) -> Result<Self> {
        let files = Self::load_md_files(directory)?;
        
        if files.is_empty() {
            anyhow::bail!("Не найдено .md файлов в указанной папке");
        }

        let mut list_state = ListState::default();
        list_state.select(Some(0));

        Ok(Self {
            mode: AppMode::FileList,
            files,
            list_state,
            current_content: vec![],
            scroll: 0,
            max_scroll: 0,
            last_key_press: Instant::now(),
            key_delay: Duration::from_millis(150),
        })
    }

    fn load_md_files(directory: &Path) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            
            if path.is_file() {
                if let Some(ext) = path.extension() {
                    if ext == "md" {
                        files.push(path);
                    }
                }
            }
        }
        
        files.sort();
        Ok(files)
    }

    fn can_process_key(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.last_key_press) >= self.key_delay {
            self.last_key_press = now;
            true
        } else {
            false
        }
    }

    fn load_file_content(&mut self) -> Result<()> {
        if let Some(idx) = self.list_state.selected() {
            let content = fs::read_to_string(&self.files[idx])
                .context("Не удалось прочитать файл")?;
            
            self.current_content = Self::render_markdown(&content);
            self.scroll = 0;
        }
        Ok(())
    }

    fn render_markdown(content: &str) -> Vec<Line<'static>> {
        let parser = Parser::new(content);
        let mut lines = Vec::new();
        let mut current_line = Vec::new();
        
        let mut in_heading = false;
        let mut heading_level = 0;
        let mut in_bold = false;
        let mut in_italic = false;
        let mut in_code = false;
        let mut in_code_block = false;
        let mut in_list = false;
        let mut in_blockquote = false;
        let mut list_number = 0;
        
        let mut table_rows: Vec<Vec<String>> = Vec::new();
        let mut current_row: Vec<String> = Vec::new();
        let mut current_cell = String::new();
        let mut in_table = false;
        let mut in_table_head = false;

        for event in parser {
            match event {
                MdEvent::Start(tag) => match tag {
                    Tag::Heading(level, _, _) => {
                        in_heading = true;
                        heading_level = match level {
                            HeadingLevel::H1 => 1,
                            HeadingLevel::H2 => 2,
                            HeadingLevel::H3 => 3,
                            HeadingLevel::H4 => 4,
                            HeadingLevel::H5 => 5,
                            HeadingLevel::H6 => 6,
                        };
                    }
                    Tag::Strong => in_bold = true,
                    Tag::Emphasis => in_italic = true,
                    Tag::CodeBlock(_) => {
                        in_code_block = true;
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                    }
                    Tag::List(start_num) => {
                        in_list = true;
                        list_number = start_num.unwrap_or(0) as usize;
                    }
                    Tag::Item => {
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                        if list_number > 0 {
                            current_line.push(Span::styled(
                                format!("  {}. ", list_number),
                                Style::default().fg(Color::Yellow),
                            ));
                            list_number += 1;
                        } else {
                            current_line.push(Span::styled(
                                "  • ",
                                Style::default().fg(Color::Yellow),
                            ));
                        }
                    }
                    Tag::BlockQuote => {
                        in_blockquote = true;
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                    }
                    Tag::Table(_) => {
                        in_table = true;
                        table_rows.clear();
                    }
                    Tag::TableHead => {
                        in_table_head = true;
                        current_row.clear();
                    }
                    Tag::TableRow => {
                        current_row.clear();
                    }
                    Tag::TableCell => {
                        current_cell.clear();
                    }
                    Tag::Paragraph => {}
                    _ => {}
                },
                MdEvent::End(tag) => match tag {
                    Tag::Heading(_, _, _) => {
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                        lines.push(Line::from(vec![]));
                        in_heading = false;
                        heading_level = 0;
                    }
                    Tag::Strong => in_bold = false,
                    Tag::Emphasis => in_italic = false,
                    Tag::CodeBlock(_) => {
                        in_code_block = false;
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                        lines.push(Line::from(vec![]));
                    }
                    Tag::List(_) => {
                        in_list = false;
                        list_number = 0;
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                        lines.push(Line::from(vec![]));
                    }
                    Tag::Item => {
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                    }
                    Tag::BlockQuote => {
                        in_blockquote = false;
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                        lines.push(Line::from(vec![]));
                    }
                    Tag::Table(_) => {
                        in_table = false;
                        Self::render_table(&mut lines, &table_rows);
                        lines.push(Line::from(vec![]));
                    }
                    Tag::TableHead => {
                        in_table_head = false;
                        table_rows.push(current_row.clone());
                        current_row.clear();
                    }
                    Tag::TableRow => {
                        table_rows.push(current_row.clone());
                        current_row.clear();
                    }
                    Tag::TableCell => {
                        current_row.push(current_cell.clone());
                        current_cell.clear();
                    }
                    Tag::Paragraph => {
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                        if !in_list && !in_blockquote && !in_table {
                            lines.push(Line::from(vec![]));
                        }
                    }
                    _ => {}
                },
                MdEvent::Text(text) => {
                    if in_table {
                        current_cell.push_str(&text);
                    } else {
                        let mut style = Style::default();
                        
                        if in_blockquote {
                            style = style.fg(Color::Gray).add_modifier(Modifier::ITALIC);
                            if current_line.is_empty() {
                                current_line.push(Span::styled("│ ", Style::default().fg(Color::DarkGray)));
                            }
                        } else if in_heading {
                            style = match heading_level {
                                1 => style.fg(Color::Cyan).add_modifier(Modifier::BOLD),
                                2 => style.fg(Color::Blue).add_modifier(Modifier::BOLD),
                                _ => style.fg(Color::Green).add_modifier(Modifier::BOLD),
                            };
                        } else if in_code_block || in_code {
                            style = style.fg(Color::Yellow).bg(Color::DarkGray);
                        } else {
                            if in_bold {
                                style = style.add_modifier(Modifier::BOLD);
                            }
                            if in_italic {
                                style = style.add_modifier(Modifier::ITALIC);
                            }
                        }
                        
                        current_line.push(Span::styled(text.to_string(), style));
                    }
                }
                MdEvent::Code(code) => {
                    in_code = true;
                    current_line.push(Span::styled(
                        code.to_string(),
                        Style::default().fg(Color::Yellow).bg(Color::DarkGray),
                    ));
                    in_code = false;
                }
                MdEvent::Rule => {
                    if !current_line.is_empty() {
                        lines.push(Line::from(std::mem::take(&mut current_line)));
                    }
                    lines.push(Line::from(Span::styled(
                        "─".repeat(60),
                        Style::default().fg(Color::DarkGray),
                    )));
                    lines.push(Line::from(vec![]));
                }
                MdEvent::SoftBreak | MdEvent::HardBreak => {
                    if in_blockquote || in_list {
                        if !current_line.is_empty() {
                            lines.push(Line::from(std::mem::take(&mut current_line)));
                        }
                        if in_blockquote {
                            current_line.push(Span::styled("│ ", Style::default().fg(Color::DarkGray)));
                        }
                    } else if !current_line.is_empty() {
                        lines.push(Line::from(std::mem::take(&mut current_line)));
                    }
                }
                _ => {}
            }
        }

        if !current_line.is_empty() {
            lines.push(Line::from(current_line));
        }

        lines
    }

    fn render_table(lines: &mut Vec<Line<'static>>, table_rows: &[Vec<String>]) {
        if table_rows.is_empty() {
            return;
        }

        let col_count = table_rows[0].len();
        let mut col_widths = vec![0; col_count];

        for row in table_rows {
            for (i, cell) in row.iter().enumerate() {
                col_widths[i] = col_widths[i].max(cell.len());
            }
        }

        let top_border = Self::create_table_border(&col_widths, "┌", "┬", "┐");
        lines.push(Line::from(Span::styled(top_border, Style::default().fg(Color::DarkGray))));

        for (row_idx, row) in table_rows.iter().enumerate() {
            let mut line_spans = vec![Span::styled("│", Style::default().fg(Color::DarkGray))];
            
            for (i, cell) in row.iter().enumerate() {
                let padded = format!(" {:<width$} ", cell, width = col_widths[i]);
                let style = if row_idx == 0 {
                    Style::default().add_modifier(Modifier::BOLD).fg(Color::Cyan)
                } else {
                    Style::default()
                };
                line_spans.push(Span::styled(padded, style));
                line_spans.push(Span::styled("│", Style::default().fg(Color::DarkGray)));
            }
            
            lines.push(Line::from(line_spans));

            if row_idx == 0 {
                let mid_border = Self::create_table_border(&col_widths, "├", "┼", "┤");
                lines.push(Line::from(Span::styled(mid_border, Style::default().fg(Color::DarkGray))));
            }
        }

        let bottom_border = Self::create_table_border(&col_widths, "└", "┴", "┘");
        lines.push(Line::from(Span::styled(bottom_border, Style::default().fg(Color::DarkGray))));
    }

    fn create_table_border(col_widths: &[usize], left: &str, mid: &str, right: &str) -> String {
        let mut border = String::from(left);
        for (i, &width) in col_widths.iter().enumerate() {
            border.push_str(&"─".repeat(width + 2));
            if i < col_widths.len() - 1 {
                border.push_str(mid);
            }
        }
        border.push_str(right);
        border
    }

    fn next_file(&mut self) {
        if self.can_process_key() {
            let i = match self.list_state.selected() {
                Some(i) => {
                    if i >= self.files.len() - 1 {
                        0
                    } else {
                        i + 1
                    }
                }
                None => 0,
            };
            self.list_state.select(Some(i));
        }
    }

    fn previous_file(&mut self) {
        if self.can_process_key() {
            let i = match self.list_state.selected() {
                Some(i) => {
                    if i == 0 {
                        self.files.len() - 1
                    } else {
                        i - 1
                    }
                }
                None => 0,
            };
            self.list_state.select(Some(i));
        }
    }

    fn scroll_up(&mut self) {
        self.scroll = self.scroll.saturating_sub(1);
    }

    fn scroll_down(&mut self) {
        if self.scroll < self.max_scroll {
            self.scroll += 1;
        }
    }
}

fn run_app<B: Backend>(terminal: &mut Terminal<B>, mut app: App) -> Result<()> {
    loop {
        terminal.draw(|f| ui(f, &mut app))?;

        if event::poll(Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                match app.mode {
                    AppMode::FileList => match key.code {
                        KeyCode::Char('q') => return Ok(()),
                        KeyCode::Down | KeyCode::Char('j') => app.next_file(),
                        KeyCode::Up | KeyCode::Char('k') => app.previous_file(),
                        KeyCode::Enter => {
                            app.load_file_content()?;
                            app.mode = AppMode::ViewingFile;
                        }
                        _ => {}
                    },
                    AppMode::ViewingFile => match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => {
                            app.mode = AppMode::FileList;
                        }
                        KeyCode::Down | KeyCode::Char('j') => app.scroll_down(),
                        KeyCode::Up | KeyCode::Char('k') => app.scroll_up(),
                        KeyCode::PageDown => {
                            for _ in 0..10 {
                                app.scroll_down();
                            }
                        }
                        KeyCode::PageUp => {
                            for _ in 0..10 {
                                app.scroll_up();
                            }
                        }
                        _ => {}
                    },
                }
            }
        }
    }
}

fn ui(f: &mut Frame, app: &mut App) {
    match app.mode {
        AppMode::FileList => {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(0), Constraint::Length(3)])
                .split(f.size());

            let items: Vec<ListItem> = app
                .files
                .iter()
                .map(|path| {
                    let filename = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    ListItem::new(filename)
                })
                .collect();

            let list = List::new(items)
                .block(
                    Block::default()
                        .title("Markdown файлы (↑↓: навигация, Enter: открыть, q: выход)")
                        .borders(Borders::ALL),
                )
                .style(Style::default().fg(Color::White))
                .highlight_style(
                    Style::default()
                        .bg(Color::DarkGray)
                        .add_modifier(Modifier::BOLD),
                );

            f.render_stateful_widget(list, chunks[0], &mut app.list_state);

            let help = Paragraph::new("↑/k: вверх | ↓/j: вниз | Enter: открыть | q: выход")
                .block(Block::default().borders(Borders::ALL).title("Справка"))
                .style(Style::default().fg(Color::Gray));

            f.render_widget(help, chunks[1]);
        }
        AppMode::ViewingFile => {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(0), Constraint::Length(3)])
                .split(f.size());

            let filename = app.files[app.list_state.selected().unwrap_or(0)]
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();

            let content_height = chunks[0].height.saturating_sub(2) as usize;
            app.max_scroll = app
                .current_content
                .len()
                .saturating_sub(content_height) as u16;

            let visible_content: Vec<Line> = app
                .current_content
                .iter()
                .skip(app.scroll as usize)
                .take(content_height)
                .cloned()
                .collect();

            let paragraph = Paragraph::new(visible_content)
                .block(
                    Block::default()
                        .title(format!("{} (Esc/q: назад)", filename))
                        .borders(Borders::ALL),
                )
                .wrap(Wrap { trim: false });

            f.render_widget(paragraph, chunks[0]);

            let help = Paragraph::new("↑/k: вверх | ↓/j: вниз | PgUp/PgDn: страница | Esc/q: назад к списку")
                .block(Block::default().borders(Borders::ALL).title("Справка"))
                .style(Style::default().fg(Color::Gray));

            f.render_widget(help, chunks[1]);
        }
    }
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;
    Ok(terminal)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    
    if args.len() != 2 {
        eprintln!("Использование: {} <путь_к_папке>", args[0]);
        eprintln!("Пример: {} ./docs", args[0]);
        std::process::exit(1);
    }

    let directory = Path::new(&args[1]);
    
    if !directory.exists() {
        anyhow::bail!("Папка '{}' не существует", directory.display());
    }
    
    if !directory.is_dir() {
        anyhow::bail!("'{}' не является папкой", directory.display());
    }

    let app = App::new(directory)?;
    let mut terminal = setup_terminal()?;
    let res = run_app(&mut terminal, app);

    restore_terminal(&mut terminal)?;

    if let Err(err) = res {
        eprintln!("Ошибка: {:?}", err);
        std::process::exit(1);
    }

    Ok(())
}