# Figures / 図表

The four charts were produced using Matplotlib, because the prior TRIA Image & Draw Engine archive was not available in the restarted work environment. They are not claimed to be TRIA-generated. All values, categories, axes and units are disclosed in the corresponding caption and figures/FIGURE-DATA.json; the source measurements and historical reported values are distinguished. make_figures.py recreates the SVG/PNG outputs using Python 3, NumPy and Matplotlib; font and renderer versions can affect byte-level output. It reproduces diagrams, not codec results.

4図はMatplotlibで作成。前回利用したTRIA描画器正本の再取得ができなかったため、TRIA自身で描画したとは主張しない。数値・条件・根拠区分は図下とFIGURE-DATA.jsonに記載し、作図のみ再現可能。実音・符号化実験は再現しない。

Figure 5 (hires): one-second independent arithmetic-signal result, 192 kHz / 24-bit / stereo. Three bars are complete file bytes (WAV and both FLACs); PCM payload is separately reported. See hires-figure-data.json and make_hires_figure.py. The PNG and SVG are ordinary Matplotlib plots, not TRIA rendering. No audio data are stored in the plot. In the private repository reading edition, plot scripts may be omitted; the separately saved research ZIP includes them.

Figures 6–8: 0.2.6 file/PCM functional pipeline, independently observed post-exec memory and first-byte times at two input lengths, and independent full stripped CLI binary-size measurements. The first is a logical software diagram, the next two are numeric plots. Source make_026_figures.py and 026-figure-data.json / 026-memory-summary.csv provided in the research archive; the private Git reading edition may omit generation scripts. All charts were made using Matplotlib, not the TRIA Image engine.
