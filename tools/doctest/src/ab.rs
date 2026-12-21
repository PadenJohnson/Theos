//! The spreadsheet's formula engine in Bravo (`src/doc/formulas.bravo`, through
//! `doc::formula`) held against the Rust one it replaced (`reference::formula`): the same
//! workbooks and formulas, the same words out, and every formula cell's value the same to
//! the bit. With it Fill (`reference::fill`) and the functions' help (`reference::fnhelp`):
//! the same cells made, the same help found. `doctest formulas`.

use crate::doc;
use doc::sheet::{Value, Workbook};

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

/// A workbook with numbers, words, truths, dates, blanks and formulas over two sheets.
fn book() -> Workbook {
    let mut wb = Workbook::new();
    wb.sheets.push(doc::sheet::Sheet::new("Q4 data"));
    let put = |wb: &mut Workbook, s: usize, cell: &str, input: &str| {
        let (r, c) = doc::sheet::parse_cell(cell).unwrap();
        wb.set_input(s, r, c, input);
    };
    for (cell, input) in [
        ("A1", "10"), ("A2", "20"), ("A3", "30.5"), ("A4", "apples"), ("A5", "TRUE"), ("A6", "-7.25"), ("A7", "1,234.5"), ("A8", "45%"), ("A9", "Pears"), ("A10", "0"),
        ("B1", "=A1+A2*2"), ("B2", "=SUM(A1:A10)"), ("B3", "=B4+1"), ("B4", "=B3+1"), ("B5", "=A1/A10"), ("B6", "=A4&\" and \"&A9"),
        ("C1", "3/9/1984"), ("C2", "2026-12-21"), ("C3", "=C2-C1"), ("C4", " spaced   words "),
        ("D1", "1e300"), ("D2", "=D1*D1"), ("D3", "=-D1"), ("D5", ""), ("E1", "=SUM(A:A)"), ("E2", "=COUNT(A1:D10)"),
        // A table to look things up in (F:H), numbers for statistics (J), x's and y's (K, L),
        // payments (M) with their dates (N), a matrix (P1:Q2).
        ("F1", "Apple"), ("G1", "1.2"), ("H1", "red"), ("F2", "Banana"), ("G2", "0.5"), ("H2", "yellow"), ("F3", "Cherry"), ("G3", "3"), ("H3", "red"),
        ("F4", "Date"), ("G4", "2.75"), ("H4", "brown"), ("F5", "Elder"), ("G5", ""), ("H5", "black"),
        ("J1", "4"), ("J2", "8"), ("J3", "15"), ("J4", "16"), ("J5", "23"), ("J6", "42"), ("J7", "8"), ("J8", "-3.5"),
        ("K1", "1"), ("K2", "2"), ("K3", "3"), ("K4", "4"), ("K5", "5"), ("L1", "2.1"), ("L2", "3.9"), ("L3", "6.2"), ("L4", "7.8"), ("L5", "10.1"),
        ("M1", "-1000"), ("M2", "300"), ("M3", "420"), ("M4", "500"), ("N1", "1/1/2024"), ("N2", "3/1/2024"), ("N3", "10/30/2024"), ("N4", "2/15/2025"),
        ("P1", "4"), ("Q1", "7"), ("P2", "2"), ("Q2", "6"),
    ] {
        put(&mut wb, 0, cell, input);
    }
    for (cell, input) in [("A1", "5"), ("A2", "=Sheet1!A1*2"), ("A3", "='Q4 data'!A1+1"), ("B1", "x")] {
        put(&mut wb, 1, cell, input);
    }
    wb
}

/// Formulas the first part of the engine answers (operators, references, the first set).
const FIRST: &[&str] = &[
    "1+2*3", "2^10", "-2^2", "50%", "A1&A2", "A4&1.5", "A1=10", "A4=\"APPLES\"", "A4<A9", "A5>1", "A10<>0", "A1<=A2", "A2>=A3",
    "\"a\"<\"B\"", "A99=\"\"", "A99=0", "TRUE=1", "1/0", "A4+1", "A7*2", "A8*100", "SUM(A1:A3)", "SUM(A1:A10)", "SUM(A1,A4)", "SUM()",
    "PRODUCT(A1:A3)", "AVERAGE(A1:A3)", "AVERAGE(A4)", "MIN(A1:A10)", "MAX(A1:A10)", "MIN()", "COUNT(A1:A10)", "COUNTA(A1:A10)", "COUNT(1,\"x\",TRUE)",
    "IF(A1>5,\"big\",\"small\")", "IF(A10,1)", "IF(A4,1,2)", "IFERROR(1/0,\"none\")", "IFERROR(A1,0)", "ROUND(2/3,2)", "ROUND(1234.5,-2)", "ROUND(-2.5,0)",
    "ROUNDUP(2.01,1)", "ROUNDDOWN(-2.99,1)", "ROUNDUP(-1.5,0)", "INT(-2.5)", "ABS(-3)", "SQRT(16)", "SQRT(-1)", "POWER(2,0.5)", "MOD(-7,3)", "MOD(7,0)",
    "AND(A1>1,A2>1)", "OR(A10,A5)", "AND(A4)", "NOT(A10)", "CONCATENATE(A4,\" \",A1,A5)", "CONCAT(A1:A3)", "LEN(A4)", "UPPER(A9)", "LOWER(\"ÉCOLE\")",
    "TRIM(C4)", "LEFT(A4,3)", "LEFT(A4)", "RIGHT(A4,2)", "RIGHT(A4,99)", "MID(A4,2,3)", "MID(A4,9,2)", "MID(A4,0,1)", "LEFT(A4,-1)", "TODAY()", "NOW()",
    "SUMIF(A1:A10,\">15\")", "COUNTIF(A1:A10,\">=10\")", "COUNTIF(A1:A10,\"apples\")", "SUMIF(A1:A3,\">=20\",A1:A3)", "COUNTIF(A1:A10,\"<>0\")",
    "Sheet2!A1*2", "'Sheet2'!A2", "Q4 data!A1", "'Q4 data'!A3", "Nope!A1", "SUM(Sheet2!A1:A3)", "B1", "B2", "B3", "B5", "B6", "C3", "D2", "D3",
    "E1", "E2", "SUM(A:A)", "SUM(A:B)", "A1:A3", "FOO(1)", "#REF!+1", "1+", "(1+2", "1.2.3", "\"open", "A_1", "SUM(1,2", "1e400", "1e-400*2",
];

/// Formulas for the rest of the engine: looking things up, dates, text, statistics, trend
/// lines, matrices, sums, tests, loans, investments, probability.
const MORE: &[&str] = &[
    "VLOOKUP(\"Cherry\",F1:H5,2,FALSE)", "VLOOKUP(\"Coconut\",F1:H5,3)", "VLOOKUP(\"cherry\",F1:H5,3,0)", "VLOOKUP(\"Zed\",F1:H5,2,FALSE)", "VLOOKUP(\"Apple\",F1:H5,4)", "VLOOKUP(\"Apple\",F1:H5,0)",
    "VLOOKUP(\"Elder\",F1:H5,2,FALSE)", "HLOOKUP(\"Banana\",F1:F5,1)", "XLOOKUP(\"Date\",F1:F5,H1:H5)", "XLOOKUP(\"Zed\",F1:F5,H1:H5,\"none\")", "XLOOKUP(\"Zed\",F1:F5,H1:H5)",
    "MATCH(15,J1:J6)", "MATCH(16,J1:J6,0)", "MATCH(\"Date\",F1:F5,0)", "MATCH(20,J1:J6,1)", "MATCH(1,J1:J6,1)", "INDEX(F1:H5,3,3)", "INDEX(J1:J8,4)", "INDEX(F1:H1,2)", "INDEX(F1:H5,9,1)",
    "CHOOSE(2,\"a\",\"b\",\"c\")", "CHOOSE(4,1,2,3)", "YEAR(C1)", "MONTH(C1)", "DAY(C2)", "YEAR(\"3/9/1984\")", "WEEKDAY(C1)", "WEEKDAY(C1,2)", "WEEKDAY(C1,3)",
    "DATE(2024,2,30)", "DATE(2024,14,1)", "DATE(2024,0,0)", "DATE(-1,1,1)", "DAYS(C2,C1)", "EDATE(C1,13)", "EDATE(\"1/31/2024\",1)", "EOMONTH(C1,-2)", "DATEDIF(C1,C2,\"Y\")",
    "DATEDIF(C1,C2,\"M\")", "DATEDIF(C1,C2,\"D\")", "DATEDIF(C1,C2,\"YM\")", "DATEDIF(C1,C2,\"MD\")", "DATEDIF(\"1/31/2024\",\"3/1/2024\",\"MD\")", "DATEDIF(C2,C1,\"Y\")",
    "HOUR(0.75)", "MINUTE(0.7512)", "SECOND(0.123456)", "HOUR(C1+0.5)", "TEXT(1234.567,\"#,##0.00\")", "TEXT(0.256,\"0.0%\")", "TEXT(C1,\"d mmmm yyyy\")", "TEXT(C1,\"ddd mm/dd/yy\")",
    "TEXT(0.6,\"h:mm AM/PM\")", "TEXT(-5.5,\"$#,##0.00\")", "TEXT(42,\"General\")", "TEXT(\"x\",\"0\")", "TEXT(45.5,\"[Red]0.0\")", "TEXT(C1+0.25,\"yyyy-mm-dd hh:mm:ss\")",
    "FIND(\"an\",\"Banana\")", "FIND(\"an\",\"Banana\",3)", "FIND(\"AN\",\"Banana\")", "SEARCH(\"AN\",\"Banana\")", "FIND(\"\",\"abc\",4)", "FIND(\"x\",\"abc\",0)",
    "SUBSTITUTE(\"a-b-c\",\"-\",\"+\")", "SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)", "SUBSTITUTE(\"a-b-c\",\"-\",\"+\",5)", "SUBSTITUTE(\"abc\",\"\",\"x\")", "REPLACE(\"abcdef\",2,3,\"X\")",
    "REPLACE(\"abc\",9,1,\"X\")", "VALUE(\"1,234.5\")", "VALUE(\"3/9/1984\")", "VALUE(\"x\")", "PROPER(\"hello wORLD o'neil élan\")", "REPT(\"ab\",3)", "REPT(\"x\",0)", "REPT(\"\",5)",
    "EXACT(\"a\",\"A\")", "TEXTJOIN(\", \",TRUE,F1:F5,\"\",G1)", "TEXTJOIN(\"-\",FALSE,G1:G5)", "MEDIAN(J1:J8)", "MEDIAN(J1:J7)", "LARGE(J1:J8,2)", "SMALL(J1:J8,1)", "SMALL(J1:J8,9)",
    "RANK(16,J1:J8)", "RANK(16,J1:J8,1)", "RANK(99,J1:J8)", "STDEV(J1:J8)", "STDEV.P(J1:J8)", "VAR(J1:J8)", "VARP(J1:J8)", "STDEV(1)", "COUNTBLANK(F1:H6)", "AVERAGEIF(J1:J8,\">5\")",
    "AVERAGEIF(F1:F5,\"*\",G1:G5)", "AVERAGEIF(H1:H5,\"red\",G1:G5)", "COUNTIFS(H1:H5,\"red\",G1:G5,\">1\")", "SUMIFS(G1:G5,H1:H5,\"red\")", "AVERAGEIFS(G1:G5,H1:H5,\"red\")",
    "MAXIFS(J1:J8,J1:J8,\"<20\")", "MINIFS(J1:J8,J1:J8,\">5\")", "MAXIFS(J1:J8,J1:J8,\">99\")", "SUMPRODUCT(K1:K5,L1:L5)", "SUMPRODUCT(K1:K5)", "SUMPRODUCT(K1:K5,L1:L4)",
    "SLOPE(L1:L5,K1:K5)", "INTERCEPT(L1:L5,K1:K5)", "RSQ(L1:L5,K1:K5)", "CORREL(K1:K5,L1:L5)", "PEARSON(L1:L5,K1:K5)", "STEYX(L1:L5,K1:K5)", "SLOPE(L1:L5,K1:K4)",
    "FORECAST(6,L1:L5,K1:K5)", "MDETERM(P1:Q2)", "MMULT(P1:Q2,P1:Q2)", "SUM(MMULT(P1:Q2,P1:Q2))", "INDEX(MINVERSE(P1:Q2),2,1)", "SUM(MINVERSE(P1:Q2))", "TRANSPOSE(P1:Q2)",
    "INDEX(LINEST(L1:L5,K1:K5),1)", "INDEX(LINEST(L1:L5,K1:K5,TRUE,TRUE),3,1)", "INDEX(LINEST(L1:L5,K1:K5,TRUE,TRUE),5,2)", "INDEX(LINEST(L1:L5,K1:K5,TRUE,TRUE),3,2)",
    "INDEX(TREND(L1:L5,K1:K5,K1:K5),3)", "TREND(L1:L5,K1:K5,7)", "SUM(LINEST(L1:L5))", "INDEX(LINEST(L1:L5,K1:K5,FALSE,TRUE),2,2)", "MINVERSE(J1:J2)",
    "PI()", "FLOOR(7.5,2)", "CEILING(7.1,0.5)", "FLOOR(5,0)", "MROUND(10,3)", "TRUNC(-4.567,2)", "TRUNC(1234.5,-2)", "SIGN(-0.1)", "EXP(1)", "EXP(1000)", "LN(10)", "LN(0)",
    "LOG(1000)", "LOG(8,2)", "LOG(8,1)", "LOG10(0.001)", "SIN(1)", "COS(PI())", "TAN(0.5)", "RADIANS(180)", "DEGREES(1)", "IFS(A1>20,\"big\",A1>5,\"mid\")", "IFS(FALSE,1)",
    "XOR(TRUE,TRUE,TRUE)", "XOR(A1:A3)", "SWITCH(2,1,\"one\",2,\"two\",\"other\")", "SWITCH(9,1,\"one\",\"other\")", "SWITCH(9,1,\"one\")", "ISBLANK(Z9)", "ISBLANK(A1)",
    "ISNUMBER(A4)", "ISTEXT(A4)", "ISERROR(1/0)", "ISNA(NA())", "IFNA(VLOOKUP(\"Zed\",F1:H5,2,FALSE),\"gone\")", "NA()", "PMT(0.05/12,360,200000)", "PMT(0,12,1200)",
    "FV(0.04/12,120,-200,-1000,1)", "PV(0.06/12,60,-500)", "PV(0,10,-100)", "NPV(0.1,M2:M4)", "IRR(M1:M4)", "IRR(J1:J3)", "XNPV(0.08,M1:M4,N1:N4)", "XIRR(M1:M4,N1:N4)",
    "RATE(360,-1073.64,200000)", "RATE(12,-100,1000,0,1)", "NPER(0.05/12,-1000,50000)", "NPER(0,-100,1000)", "IPMT(0.05/12,1,360,200000)", "PPMT(0.05/12,10,360,200000,0,1)",
    "IPMT(0.1,1,10,1000,0,1)", "IPMT(0.1,11,10,1000)", "NORM.DIST(1,0,1,TRUE)", "NORM.DIST(1,0,1,FALSE)", "NORM.S.DIST(-1.5,TRUE)", "NORMSDIST(2)", "NORM.INV(0.9,10,2)",
    "NORM.S.INV(0.01)", "NORM.S.INV(0.995)", "NORMSINV(1)", "STANDARDIZE(12,10,2)", "T.DIST(1.5,10,TRUE)", "T.DIST(1.5,10,FALSE)", "T.DIST.RT(2,5)", "T.DIST.2T(2,5)",
    "TDIST(2,5,1)", "TDIST(2,5,2)", "TDIST(-2,5,2)", "T.INV(0.95,10)", "T.INV.2T(0.05,10)", "TINV(0.05,3)", "CONFIDENCE(0.05,2,50)", "CONFIDENCE.T(0.05,2,10)", "CONFIDENCE.T(0.05,2,1)",
    "BINOM.DIST(3,10,0.5,FALSE)", "BINOM.DIST(3,10,0.5,TRUE)", "BINOMDIST(0,10,0,FALSE)", "POISSON.DIST(2,3,FALSE)", "POISSON(2,3,TRUE)", "EXPON.DIST(1,2,TRUE)", "EXPONDIST(1,2,FALSE)",
    "CHISQ.DIST(3,4,TRUE)", "CHISQ.DIST(3,4,FALSE)", "CHISQ.DIST.RT(3,4)", "CHIDIST(10,3)", "CHISQ.INV(0.95,4)", "CHISQ.INV.RT(0.05,4)", "CHIINV(0.5,10)", "GAMMALN(4.5)", "GAMMALN(0)",
    "ERF(1)", "ERF(0.5,1.5)", "ERFC(0.3)", "PERCENTILE(J1:J8,0.3)", "PERCENTILE(J1:J8,1.5)", "QUARTILE(J1:J8,1)", "QUARTILE.INC(J1:J8,4)", "QUARTILE(J1:J8,5)", "MEDIAN()",
    "VLOOKUP(1,2,3,4,5)", "IF(1)", "PERCENTILE.INC(J1:J8,0)", "WEEKDAY()", "INDEX(F1:H5)",
];

/// Formulas for the last of the engine: whole numbers, bases, more statistics, text, dates
/// and times, where a formula is, SUBTOTAL, depreciation.
const EXTRA: &[&str] = &[
    "SUMSQ(1,2,3)", "SUMSQ(J1:J8)", "GCD(12,18,30)", "GCD(0,7)", "GCD(-1,2)", "LCM(4,6,10)", "LCM(4,0)", "LCM(9007199254740990,3)", "FACT(5)", "FACT(170)", "FACT(171)", "FACT(0)",
    "COMBIN(10,3)", "COMBIN(60,30)", "PERMUT(10,3)", "COMBIN(3,5)", "QUOTIENT(7,2)", "QUOTIENT(-7,2)", "QUOTIENT(1,0)", "EVEN(1.5)", "EVEN(-3)", "ODD(2)", "ODD(-0.5)",
    "EVEN(0)", "ISEVEN(2.9)", "ISODD(-3)", "ASIN(0.5)", "ASIN(2)", "ACOS(-1)", "ATAN(1)", "SINH(1)", "COSH(1)", "TANH(0.5)", "ASINH(1)", "ACOSH(1)", "ACOSH(0.5)", "ATANH(0.5)",
    "ATANH(1)", "SQRTPI(2)", "SQRTPI(-1)", "ATAN2(1,1)", "ATAN2(0,0)", "ATAN2(-1,0)", "BASE(255,16)", "BASE(5,2,8)", "BASE(5,37)", "BASE(-1,2)", "DECIMAL(\"FF\",16)",
    "DECIMAL(\"zz\",36)", "DECIMAL(\"FFFFFFFFFFFFFFFF\",16)", "DECIMAL(\"10000000000000000\",16)", "DECIMAL(\"+101\",2)", "DECIMAL(\"12\",2)", "DECIMAL(\"\",10)",
    "DEC2BIN(10)", "DEC2BIN(-1)", "DEC2BIN(10,8)", "DEC2BIN(10,2)", "DEC2BIN(512)", "DEC2HEX(255)", "DEC2HEX(-255)", "DEC2OCT(64,4)", "BIN2DEC(\"1111111111\")", "BIN2DEC(\"101\")",
    "HEX2DEC(\"FFFFFFFFFF\")", "HEX2DEC(\"7fffffffff\")", "OCT2DEC(\"777\")", "BIN2DEC(\"102\")", "BIN2DEC(\"11111111111\")", "ROMAN(1999)", "ROMAN(0)", "ROMAN(4000)",
    "ARABIC(\"MCMXCIX\")", "ARABIC(\" -xiv \")", "ARABIC(\"\")", "ARABIC(\"ABC\")", "MODE(1,2,2,3,3)", "MODE(1,2,3)", "MODE(J1:J8)", "GEOMEAN(1,2,4)", "GEOMEAN(1,0)",
    "HARMEAN(1,2,4)", "AVEDEV(J1:J8)", "DEVSQ(J1:J8)", "SKEW(J1:J8)", "KURT(J1:J8)", "SKEW(1,2)", "KURT(1,1,1,1)", "COVARIANCE.P(K1:K5,L1:L5)", "COVARIANCE.S(K1:K5,L1:L5)",
    "COVAR(L1:L5,K1:K5)", "COVARIANCE.S(K1,L1)", "AVERAGEA(A1:A10)", "MAXA(A1:A10)", "MINA(A1:A10)", "AVERAGEA()", "PERCENTRANK(J1:J8,8)", "PERCENTRANK(J1:J8,10)",
    "PERCENTRANK(J1:J8,10,5)", "PERCENTRANK(J1:J8,100)", "PERCENTRANK.INC(J1:J8,-3.5)", "RANK.AVG(8,J1:J8)", "RANK.AVG(8,J1:J8,1)", "RANK.AVG(9,J1:J8)",
    "TRIMMEAN(J1:J8,0.25)", "TRIMMEAN(J1:J8,0)", "TRIMMEAN(J1:J8,1)", "LOGEST(L1:L5,K1:K5)", "GROWTH(L1:L5,K1:K5,6)", "GROWTH(L1:L5)", "LOGEST(J1:J8)",
    "CHAR(65)", "CHAR(233)", "CHAR(0)", "UNICHAR(9731)", "UNICHAR(55296)", "CODE(\"A\")", "CODE(\"€\")", "UNICODE(\"€\")", "CODE(\"\")", "CLEAN(\"a\tb\")",
    "FIXED(1234.567)", "FIXED(1234.567,1,TRUE)", "FIXED(-1234.567,-2)", "FIXED(0.004,2)", "FIXED(-0.004,2)", "DOLLAR(1234.5)", "DOLLAR(-1234.5,0)", "DOLLAR(99.995)",
    "NUMBERVALUE(\"1.234,5\",\",\",\".\")", "NUMBERVALUE(\" 12 % \")", "NUMBERVALUE(\"\")", "NUMBERVALUE(\"x\")", "NUMBERVALUE(\"inf\")", "NUMBERVALUE(\"-Infinity\")",
    "T(\"x\")", "T(5)", "N(TRUE)", "N(\"x\")", "N(5)", "TEXTBEFORE(\"a-b-c\",\"-\")", "TEXTBEFORE(\"a-b-c\",\"-\",2)", "TEXTAFTER(\"a-b-c\",\"-\",-1)", "TEXTAFTER(\"a-b-c\",\"-\",-3)",
    "TEXTBEFORE(\"abc\",\"x\")", "TEXTAFTER(\"abc\",\"\")", "TIME(14,30,15)", "TIME(25,0,0)", "TIME(-1,0,0)", "TIMEVALUE(\"6:30 PM\")", "TIMEVALUE(\"18:30:15\")",
    "TIMEVALUE(\"3/9/2026 6:30 AM\")", "TIMEVALUE(\"12 AM\")", "TIMEVALUE(\"25:00\")", "TIMEVALUE(\"6\")", "DATEVALUE(\"3/9/2026 6:30\")", "DATEVALUE(\"x\")",
    "WEEKNUM(C1)", "WEEKNUM(C1,2)", "WEEKNUM(C1,21)", "WEEKNUM(C1,14)", "WEEKNUM(C1,9)", "ISOWEEKNUM(\"1/1/2021\")", "ISOWEEKNUM(C2)", "YEARFRAC(C1,C2)", "YEARFRAC(C1,C2,1)",
    "YEARFRAC(\"1/1/2024\",\"7/1/2024\",1)", "YEARFRAC(\"6/1/2023\",\"3/1/2024\",1)", "YEARFRAC(C2,C1,2)", "YEARFRAC(C1,C2,3)", "YEARFRAC(C1,C2,4)", "YEARFRAC(C1,C2,7)",
    "DAYS360(\"1/31/2024\",\"3/31/2024\")", "DAYS360(\"2/29/2024\",\"2/28/2025\")", "DAYS360(\"3/31/2024\",\"1/31/2024\",TRUE)", "NETWORKDAYS(C1,C1+30)",
    "NETWORKDAYS(C1+30,C1,N1:N4)", "NETWORKDAYS(\"1/1/2024\",\"3/1/2024\",N1:N4)", "WORKDAY(C1,10)", "WORKDAY(C1,-10)", "WORKDAY(\"12/20/2023\",10,N1:N4)",
    "ISLOGICAL(A5)", "ISLOGICAL(A1)", "ISNONTEXT(A4)", "ISNONTEXT(Z1)", "ISFORMULA(B1)", "ISFORMULA(A1)", "ISFORMULA(1)", "TYPE(A1)", "TYPE(A4)", "TYPE(A5)", "TYPE(1/0)",
    "TYPE(A1:A3)", "TYPE(Z9)", "ROW(C5)", "COLUMN(C5:E9)", "ROW()", "COLUMN()", "ROW(1)", "ROWS(A1:C9)", "COLUMNS(A1:C9)", "ROWS(A:A)", "ROWS(5)", "ADDRESS(3,4)",
    "ADDRESS(3,4,2)", "ADDRESS(3,4,3)", "ADDRESS(3,4,4)", "ADDRESS(3,28,1,TRUE,\"My sheet\")", "ADDRESS(3,4,5)", "ADDRESS(0,1)", "SUBTOTAL(9,J1:J8)", "SUBTOTAL(1,J1:J8)",
    "SUBTOTAL(2,A1:A10)", "SUBTOTAL(3,A1:A10)", "SUBTOTAL(4,J1:J8)", "SUBTOTAL(5,J1:J8)", "SUBTOTAL(6,K1:K5)", "SUBTOTAL(7,J1:J8)", "SUBTOTAL(8,J1:J8)", "SUBTOTAL(10,J1:J8)",
    "SUBTOTAL(11,J1:J8)", "SUBTOTAL(109,J1:J8)", "SUBTOTAL(12,J1:J8)", "SUBTOTAL(1,Z1:Z5)", "CUMIPMT(0.05/12,360,200000,1,12,0)", "CUMPRINC(0.05/12,360,200000,13,24,1)",
    "CUMIPMT(0,360,200000,1,12,0)", "EFFECT(0.05,12)", "NOMINAL(0.05,4)", "EFFECT(0,4)", "SLN(10000,1000,5)", "SLN(1,1,0)", "SYD(10000,1000,5,2)", "DDB(10000,1000,5,2)",
    "DDB(10000,1000,5,5,1.5)", "DB(10000,1000,5,1)", "DB(10000,1000,5,6,7)", "DB(10000,1000,5,7)", "PDURATION(0.05,100,200)", "PDURATION(0,1,2)", "RRI(10,100,200)", "RRI(0,1,2)",
    "SUMSQ()", "GCD()", "FACT(1,2)",
];

/// What a formula comes to, as each engine has it.
fn said(wb: &Workbook, f: &str) -> (String, String) {
    (crate::reference::formula::eval_text(wb, 0, f), doc::formula::eval_text(wb, 0, f))
}

/// `native`: the engine with machine code, where this computer can run it.
pub fn formulas(native: bool) -> i32 {
    if native {
        doc::formula::set_machine(|code| {
            crate::bravo::native::make(code, &mut |bytes| runnable(bytes));
        });
    }
    if native {
        // How much of the engine has machine code of its own (the rest is run as
        // instructions).
        let read = |name: &str| std::fs::read_to_string(format!("{}/../../src/doc/{}.bravo", env!("CARGO_MANIFEST_DIR"), name)).map_err(|e| e.to_string());
        if let Ok(code) = crate::bravo::compile_for(&read("formulas").unwrap_or_default(), "formulas", &mut |n| read(n), false) {
            let seen = crate::bravo::native::covered(&code);
            let (yes, all) = seen.iter().flatten().fold((0, 0), |(y, a), &c| (y + c as usize, a + 1));
            println!("machine code for {} of the engine's {} instructions", yes, all);
            if std::env::var("COVER").is_ok() {
                let mut rows: Vec<(usize, usize, String, String)> = Vec::new();
                for (k, f) in code.functions.iter().enumerate() {
                    let Some(s) = seen.get(k) else { continue };
                    let no = s.iter().filter(|c| !**c).count();
                    if no > 0 {
                        let kinds: std::collections::BTreeSet<String> = s.iter().enumerate().filter(|(_, c)| !**c).map(|(i, _)| { let d = format!("{:?}", code.chunks[k].ops[i]); String::from(d.split(|c: char| c == '(' || c == ' ' || c == '{').next().unwrap_or("")) }).collect();
                        rows.push((no, s.len(), f.name.clone(), format!("{:?}", kinds)));
                    }
                }
                rows.sort_by(|a, b| b.0.cmp(&a.0));
                for r in rows.iter().take(40) {
                    println!("  {:>5}/{:<5} {:<24} {}", r.0, r.1, r.2, r.3);
                }
            }
        }
    }
    let problems = doc::formula::problems();
    if !problems.is_empty() {
        problems.iter().for_each(|p| println!("{}", p));
        return 1;
    }
    // The engine made ready (read, checked, made into instructions and machine code), the
    // first time it's asked anything.
    let t = std::time::Instant::now();
    let _ = doc::formula::known();
    println!("the engine made ready in {:.0} ms{}", t.elapsed().as_secs_f64() * 1000.0, if native { " (with its machine code)" } else { "" });
    let mut wrong = 0;
    let wb = book();
    for f in FIRST.iter().chain(MORE).chain(EXTRA) {
        let (rust, bravo) = said(&wb, f);
        if std::env::var("SHOW").is_ok() {
            println!("={:<40} {}", f, bravo);
        }
        if rust != bravo {
            wrong += 1;
            println!("FAIL ={:<36} Rust {:?}, Bravo {:?}", f, rust, bravo);
        }
    }
    // Every formula cell's value, to the bit: the workbook's own, and each formula above
    // put in a cell of a sheet of its own.
    let mut wb = wb;
    wb.sheets.push(doc::sheet::Sheet::new("All"));
    let last = wb.sheets.len() - 1;
    for (i, f) in FIRST.iter().chain(MORE).chain(EXTRA).enumerate() {
        wb.set_input(last, i as u32, 0, &format!("={}", f));
    }
    let rust = crate::reference::formula::evaluate_all(&wb);
    let bravo = doc::formula::evaluate_all(&wb);
    for (k, v) in &rust {
        match bravo.get(k) {
            Some(b) if same(v, b) => {}
            other => {
                wrong += 1;
                println!("FAIL cell {:?}: Rust {:?}, Bravo {:?}", k, v, other);
            }
        }
    }
    if bravo.len() != rust.len() {
        wrong += 1;
        println!("FAIL {} formula cells in Rust, {} in Bravo", rust.len(), bravo.len());
    }
    println!("{} formulas and {} cells: {} different", FIRST.len() + MORE.len() + EXTRA.len(), rust.len(), wrong);
    // How long the workbook takes to work out (after the first time, which makes the
    // engine ready), each way: for Bravo, every formula read, and with the formulas read
    // the time before (as after an edit).
    let time = |f: &dyn Fn()| {
        let t = std::time::Instant::now();
        for _ in 0..20 {
            f();
        }
        t.elapsed().as_secs_f64() * 1000.0 / 20.0
    };
    let r = time(&|| drop(crate::reference::formula::evaluate_all(&wb)));
    let first = time(&|| {
        doc::formula::forget_read();
        drop(doc::formula::evaluate_all(&wb))
    });
    let again = time(&|| drop(doc::formula::evaluate_all(&wb)));
    if std::env::var("LOOP").is_ok() {
        for _ in 0..200 {
            drop(doc::formula::evaluate_all(&wb));
        }
        return 0;
    }
    println!("working out the workbook ({} formula cells): Rust {:.2} ms, Bravo {:.2} ms, {:.2} ms with them read before{}", rust.len(), r, first, again, if native { " (machine code)" } else { "" });
    wrong += filling();
    wrong += helping();
    (wrong > 0) as i32
}

/// Blocks to carry on: numbers, dates, numbered words, day and month names, words,
/// formulas, gaps.
const BLOCKS: &[&[&str]] = &[
    &["1"], &["1", "2"], &["1", "2", "4"], &["7"], &["10", "20"], &["5", "6"], &["-3", "0.5"], &["1e300", "-1e300"],
    &["0", "0"], &["2", "2", "2"], &["1.5", "2.25", "3"], &["0.1", "0.2", "0.3", "0.4"], &["-0"], &["1E-320", "2E-320"],
    &["3/30/2026"], &["1/31/2026", "3/31/2026"], &["12/31/2025", "1/31/2026"], &["1/15/2026", "2/15/2026", "3/15/2026"],
    &["1/1/2026", "1/8/2026"], &["2/29/2024", "2/28/2025"], &["1/31/2026", "1/31/2027"], &["5/31/2026", "3/31/2026"],
    &["1/1/1900"], &["12/31/9999", "1/31/9999"], &["8/15/2026", "8/15/2026"],
    &["Item 1"], &["Q5", "Q10"], &["Room 008"], &["Item 1 "], &["Week 10 notes"], &["x-1"], &["A1", "A3"], &["Q9", "Q10", "Q11"],
    &["Item 3", "Item 2"], &["007"], &["a1234567890123456"], &["a123456789012345"], &["Step 2", "Step 4", "Step 7"],
    &["Box 1", "Bag 2"], &["Lot 09", "Lot 10"], &["n 0"], &["Été 4"], &["Item\u{a0}5"], &["Part 3\u{3000}"],
    &["Fri"], &["January", "March"], &["MONDAY"], &["mon", "wed"], &["May"], &["Sun", "Mon"], &["Dec", "Jan"], &["march", "May"],
    &["Monday", "Jan"], &["Mon", "Monday"], &["Thursday", "Monday"], &["Sat", "Mon", "Wed"], &["Jan", "Feb", "Apr"], &["  Tue "],
    &["Ma"], &["Mayday"], &["SEPT"], &["jUNE", "July"],
    &["yes", "no"], &["", "x"], &["Ünïcode 5"], &["  lead 3"], &["TRUE"], &["1", "", "3"], &["", ""], &["one", "2"],
    &["=A1*10"], &["=1+1", "5"], &["=SUM(F1:F3)", "=F2"], &["#N/A"],
];

/// Every block carried every way, by one cell and by four, and in two columns (or rows)
/// side by side, with the Rust Fill and with Bravo's: the sheets after must match.
fn filling() -> i32 {
    use doc::fill::Way;
    let mut wrong = 0;
    let mut tried = 0;
    for (b, block) in BLOCKS.iter().enumerate() {
        for way in [Way::Down, Way::Up, Way::Right, Way::Left] {
            for n in [1u32, 4] {
                let along = matches!(way, Way::Down | Way::Up);
                let mut wb = Workbook::new();
                let (r0, c0) = (10u32, 6u32);
                for (i, input) in block.iter().enumerate() {
                    let i = i as u32;
                    let (r, c) = if along { (r0 + i, c0) } else { (r0, c0 + i) };
                    wb.set_input(0, r, c, input);
                    // A second line beside it: the next block's cells.
                    let other = BLOCKS[(b + 1) % BLOCKS.len()];
                    if let Some(x) = other.get(i as usize) {
                        let (r, c) = if along { (r, c + 1) } else { (r + 1, c) };
                        wb.set_input(0, r, c, x);
                    }
                }
                let k = block.len() as u32 - 1;
                let blk = if along { (r0, c0, r0 + k, c0 + 1) } else { (r0, c0, r0 + 1, c0 + k) };
                let mut rust = wb.clone();
                crate::reference::fill::fill(&mut rust, 0, blk, way, n);
                let mut bravo = wb.clone();
                bravo.fill(0, blk, way, n);
                tried += 1;
                let (a, z) = (format!("{:?} {:?}", rust.sheets[0].cells, rust.sheets[0].styles), format!("{:?} {:?}", bravo.sheets[0].cells, bravo.sheets[0].styles));
                if a != z {
                    wrong += 1;
                    println!("FAIL fill {:?} {:?} by {}:\n  Rust  {}\n  Bravo {}", block, way, n, a, z);
                }
            }
        }
    }
    println!("{} fills: {} different", tried, wrong);
    wrong
}

/// The help table, the kinds, the names found for every start of every name, and what's
/// being typed at every place in some formulas.
fn helping() -> i32 {
    use crate::reference::fnhelp as old;
    use doc::fnhelp as new;
    let mut wrong = 0;
    let mut tried = 0;
    let mut check = |what: String, a: String, b: String| {
        tried += 1;
        if a != b {
            wrong += 1;
            println!("FAIL help {}: Rust {}, Bravo {}", what, a, b);
        }
    };
    check(String::from("kinds"), format!("{:?}", old::KINDS), format!("{:?}", new::kinds()));
    let (all_old, all_new): (Vec<_>, Vec<_>) = (old::all().collect(), new::all().collect());
    check(String::from("table"), format!("{:?}", all_old), format!("{:?}", all_new.iter().map(|h| old::Help { name: h.name, args: h.args, what: h.what, kind: h.kind }).collect::<Vec<_>>()));
    let names = |v: Vec<old::Help>| format!("{:?}", v.iter().map(|h| h.name).collect::<Vec<_>>());
    let names_new = |v: Vec<new::Help>| format!("{:?}", v.iter().map(|h| h.name).collect::<Vec<_>>());
    let mut prefixes: Vec<String> = vec![String::new(), "Z".into(), "zz".into(), "é".into(), "sum ".into(), "ß".into(), "1".into(), ".".into()];
    for h in &all_old {
        for k in 1..=h.name.len() {
            prefixes.push(String::from(&h.name[..k]));
            prefixes.push(h.name[..k].to_ascii_lowercase());
        }
    }
    prefixes.sort();
    prefixes.dedup();
    for p in &prefixes {
        check(format!("starting {:?}", p), names(old::starting(p)), names_new(new::starting(p)));
    }
    for h in &all_old {
        for name in [String::from(h.name), h.name.to_ascii_lowercase(), format!("{}X", h.name)] {
            let g = |x: Option<&str>| format!("{:?}", x);
            check(format!("get {}", name), g(old::get(&name).map(|h| h.name)), g(new::get(&name).map(|h| h.name)));
        }
    }
    for f in [
        "=1+vlo", "=VLOOKUP(A1,B1:C9,", "=SUM(A1", "=IF(SUM(A1:A3,", "=IF(A1=\"sum", "=if(a1>2,sum(b1:b3),average(c1,c2)", "=SUM((A1+2),3)",
        "=NOPE(1,2", "=x.y(", "=T.INV.2T(0.05,", "=\"a\"&concat(\"(\",", "=sum(a1:a3))+co", "=_xlfn.CONCAT(1", "=Ab12", "=ab12c", "=A1B",
        "=SUM(Sheet2!A1,", "='My sheet'!A1+su", "=été(", "=SUM(1,,,", "=((((", "=))))max(", "=IF(1,IF(2,IF(3,", "=5e3+ex", "=$A$1+su",
    ] {
        for caret in 0..=f.chars().count() + 2 {
            check(format!("context {:?} at {}", f, caret), format!("{:?}", old::context(f, caret)), format!("{:?}", new::context(f, caret)));
        }
    }
    println!("{} help checks: {} different", tried, wrong);
    wrong
}

/// Memory that may be run, for programs' machine code: one long stretch asked of Linux
/// the first time, handed out a piece after another and never taken back (as `tools/bravotest` does).
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64")))]
static RUNNABLE: std::sync::Mutex<(usize, usize)> = std::sync::Mutex::new((0, 0));
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64")))]
const RUNNABLE_ALL: usize = 512 << 20;

#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64")))]
fn runnable(bytes: &[u8]) -> Option<usize> {
    let mut all = RUNNABLE.lock().ok()?;
    if all.0 == 0 {
        // mmap(nowhere in particular, so long, to read, write and run, its own and of no file)
        let at: isize;
        #[cfg(target_arch = "aarch64")]
        unsafe {
            std::arch::asm!("svc 0", in("x8") 222usize, inlateout("x0") 0usize => at, in("x1") RUNNABLE_ALL, in("x2") 7usize, in("x3") 0x4022usize, in("x4") -1isize, in("x5") 0usize);
        }
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::asm!("syscall", inlateout("rax") 9isize => at, in("rdi") 0usize, in("rsi") RUNNABLE_ALL, in("rdx") 7usize, in("r10") 0x4022usize, in("r8") -1isize, in("r9") 0usize, out("rcx") _, out("r11") _);
        }
        if at <= 0 {
            return None;
        }
        *all = (at as usize, at as usize + RUNNABLE_ALL);
    }
    let at = (all.0 + 15) & !15;
    if at + bytes.len() > all.1 {
        return None;
    }
    all.0 = at + bytes.len();
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        // (An ARM processor keeps what it's about to run apart from what's been written:
        // it's told the two are to be made the same there.)
        #[cfg(target_arch = "aarch64")]
        {
            let (from, to) = (at & !15, at + bytes.len());
            let mut p = from;
            while p < to {
                std::arch::asm!("dc cvau, {0}", in(reg) p);
                p += 16;
            }
            std::arch::asm!("dsb ish");
            p = from;
            while p < to {
                std::arch::asm!("ic ivau, {0}", in(reg) p);
                p += 16;
            }
            std::arch::asm!("dsb ish", "isb");
        }
    }
    Some(at)
}

#[cfg(not(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64"))))]
fn runnable(_bytes: &[u8]) -> Option<usize> {
    None
}
