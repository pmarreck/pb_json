module Editor exposing (Action(..), Copy, Model, State, accept, active, init, start, update, view)

import Document exposing (Direction(..))
import Html exposing (Html, button, div, h2, h3, p, pre, section, span, text, textarea)
import Html.Attributes exposing (attribute, class, disabled, hidden, id, spellcheck, value)
import Html.Events exposing (onClick, onInput)
import Json.Encode as Encode
import Protocol exposing (Reply(..))


type State
    = Checking Int
    | Verified Bool
    | Problem String


type Copy
    = None
    | Copying Int Direction
    | Done Direction Bool


type alias Model =
    { plain : String
    , wire : String
    , state : State
    , source : Direction
    , bytes : Bool
    , copy : Copy
    }


type Action
    = Edit Direction String
    | Toggle
    | CopyText Direction
    | Reset
    | Controls
    | Sample


init : String -> String -> Model
init plain wire =
    { plain = plain, wire = wire, source = Ordinary, state = Verified True, bytes = False, copy = None }


field : Direction -> String
field side =
    case side of
        Ordinary ->
            "plain"

        Printable ->
            "wire"


content : Direction -> Model -> String
content side model =
    case side of
        Ordinary ->
            model.plain

        Printable ->
            model.wire


active : Model -> List Int
active model =
    let
        checking : List Int
        checking =
            case model.state of
                Checking job ->
                    [ job ]

                _ ->
                    []
    in
    case model.copy of
        Copying job _ ->
            job :: checking

        _ ->
            checking


accept : Int -> Reply -> Model -> Model
accept job reply model =
    case model.copy of
        Copying pending side ->
            if pending == job then
                case reply of
                    Copied ok ->
                        { model | copy = Done side ok }

                    _ ->
                        { model | copy = None, state = Problem "Clipboard operation failed." }

            else
                converted reply model

        _ ->
            converted reply model


converted : Reply -> Model -> Model
converted reply model =
    case reply of
        Converted result ->
            case model.source of
                Ordinary ->
                    { model | wire = result.value, state = Verified result.exact }

                Printable ->
                    { model | plain = result.value, state = Verified result.exact }

        Invalid diagnostic ->
            { model | state = Problem ("Line " ++ String.fromInt diagnostic.line ++ ", column " ++ String.fromInt diagnostic.column ++ " (byte " ++ String.fromInt diagnostic.offset ++ ") · " ++ diagnostic.message) }

        Failed reason ->
            { model | state = Problem reason }

        _ ->
            { model | state = Problem "Unexpected conversion response." }


start : Int -> Direction -> String -> Encode.Value
start job side source =
    Encode.object
        [ ( "id", Encode.int job )
        , ( "tag", Encode.string "convert" )
        , ( "text", Encode.string source )
        , ( "decode", Encode.bool (side == Printable) )
        ]


update : Int -> { a | plain : String, sample : String } -> Action -> Model -> ( Model, Maybe Encode.Value )
update job fixtures action model =
    case action of
        Toggle ->
            ( { model | bytes = not model.bytes }, Nothing )

        CopyText side ->
            ( { model | copy = Copying job side }
            , Just (Encode.object [ ( "id", Encode.int job ), ( "tag", Encode.string "copy" ), ( "field", Encode.string (field side) ), ( "text", Encode.string (content side model) ) ])
            )

        Controls ->
            update job fixtures (Edit Ordinary Document.controls) model

        Sample ->
            update job fixtures (Edit Ordinary fixtures.sample) model

        Reset ->
            update job fixtures (Edit Ordinary fixtures.plain) { model | bytes = False }

        Edit side source ->
            let
                edited : Model
                edited =
                    { model
                        | source = side
                        , copy = None
                        , state = Checking job
                        , plain =
                            if side == Ordinary then
                                source

                            else
                                ""
                        , wire =
                            if side == Printable then
                                source

                            else
                                ""
                    }
            in
            if String.length source > Document.limit || Document.size source > Document.limit then
                ( { edited | state = Problem "Input exceeds 16 KiB. Shorten the document or use the CLI." }
                , Just (Encode.object [ ( "id", Encode.int job ), ( "tag", Encode.string "cancelEditor" ) ])
                )

            else
                ( edited, Just (start job side source) )


comparison : Model -> Html Action
comparison model =
    let
        status : String -> String -> String -> Html Action
        status kind message difference =
            div [ class "feedback" ]
                [ Html.output [ id "status", attribute "data-state" kind ] [ text message ]
                , span [ id "delta" ] [ text difference ]
                , button [ id "inspect", onClick Toggle, attribute "aria-expanded" (boolString model.bytes), attribute "aria-controls" "bytes" ] [ text "UTF-8 bytes" ]
                ]
    in
    case model.state of
        Checking _ ->
            status "pending" "Checking round trip…" ""

        Problem message ->
            status "error" message ""

        Verified exact ->
            status
                (if exact then
                    "exact"

                 else
                    "changed"
                )
                (if exact then
                    "Round trip verified · identical bytes"

                 else
                    "Round trip changed bytes · check string escapes or reserved tags"
                )
                (Document.difference (Document.size model.plain) (Document.size model.wire))


boolString : Bool -> String
boolString flag =
    if flag then
        "true"

    else
        "false"


pane : Model -> Direction -> String -> Html Action
pane model side title =
    let
        source : String
        source =
            content side model

        key : String
        key =
            field side

        invalid : Bool
        invalid =
            case model.state of
                Problem _ ->
                    side == model.source

                _ ->
                    False

        caption : String
        caption =
            case model.copy of
                Done target ok ->
                    if target /= side then
                        "Copy"

                    else if ok then
                        "Copied"

                    else
                        "Selected"

                _ ->
                    "Copy"
    in
    section []
        [ div [ class "bar" ]
            [ h2 [ id (key ++ "-label") ] [ text title ]
            , span [ class "size" ]
                [ text
                    (if String.length source > Document.limit && model.source == side then
                        ">16 KiB"

                     else
                        Document.label source
                    )
                ]
            , button [ onClick (CopyText side), disabled (String.isEmpty source), attribute "aria-label" (caption ++ " " ++ title) ] [ text caption ]
            ]
        , textarea
            [ id key
            , value source
            , onInput (Edit side)
            , spellcheck False
            , attribute "aria-labelledby" (key ++ "-label")
            , attribute "aria-describedby" "hint"
            , attribute "aria-invalid" (boolString invalid)
            , attribute "autocomplete" "off"
            , attribute "autocapitalize" "off"
            ]
            []
        ]


view : Model -> Html Action
view model =
    let
        dump : String -> Direction -> Html Action
        dump title side =
            let
                source : String
                source =
                    content side model
            in
            section []
                [ h3 [] [ text title ]
                , pre []
                    [ text
                        (if side == model.source && String.length source > Document.limit then
                            "Input too large to display."

                         else
                            Document.hex source
                        )
                    ]
                ]
    in
    section [ class "roundtrip", attribute "aria-label" "Round trip" ]
        [ div [ class "toolbar" ]
            [ p [ id "hint" ] [ text "Edit either document to convert it." ]
            , div [ class "buttons" ]
                [ button [ id "all-controls", onClick Controls ] [ text "All 32 controls" ]
                , button [ id "sample", onClick Sample ] [ text "Paths & tags" ]
                , button [ id "reset", onClick Reset ] [ text "Reset" ]
                ]
            ]
        , div [ class "panes" ] [ pane model Ordinary "Ordinary JSON", pane model Printable "PB JSON" ]
        , comparison model
        , div [ id "bytes", hidden (not model.bytes) ]
            (if model.bytes then
                [ p [] [ text "Hexadecimal bytes in editor order. The U+F000 marker uses EF 80 80. Line endings are LF." ]
                , div [ class "panes" ] [ dump "Ordinary JSON" Ordinary, dump "PB JSON" Printable ]
                ]

             else
                []
            )
        ]
