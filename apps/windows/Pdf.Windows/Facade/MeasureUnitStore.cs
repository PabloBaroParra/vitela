using Pdf.Windows.Viewer;

namespace Pdf.Windows.Facade;

/// <summary>
/// Remembers the unit the reader chose for on-screen lengths, as its symbol in
/// a one-line file. Missing, unreadable or unknown content is millimetres, and
/// a choice that cannot be written still holds until the window closes.
/// </summary>
public sealed class MeasureUnitStore(string path)
{
    public static string DefaultPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Vitela",
        "measure-unit.txt");

    public MeasureUnit Load()
    {
        try
        {
            return File.Exists(path) ? MeasureUnits.Parse(File.ReadLines(path).FirstOrDefault()?.Trim()) : MeasureUnit.Mm;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return MeasureUnit.Mm;
        }
    }

    /// <summary>False when the choice could not be written.</summary>
    public bool Save(MeasureUnit unit)
    {
        try
        {
            if (Path.GetDirectoryName(path) is { Length: > 0 } directory) Directory.CreateDirectory(directory);
            File.WriteAllText(path, unit.Symbol());
            return true;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }
}
