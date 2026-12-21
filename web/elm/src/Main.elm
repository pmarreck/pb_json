port module Main exposing (Model, Msg, main)

import Browser
import Browser.Dom as Dom
import Console
import Document
import Editor
import Html exposing (Html, div, text)
import Html.Attributes exposing (attribute, class, id)
import Json.Decode as Decode
import Json.Encode as Encode
import Protocol exposing (Reply(..))
import Task


port request : Encode.Value -> Cmd msg


port receive : (Decode.Value -> msg) -> Sub msg


type alias Samples =
    { plain : String, wire : String, sample : String, pbSample : String, fragment : String }


type alias Workspace =
    { samples : Samples
    , serial : Int
    , editor : Editor.Model
    , command : Console.Model
    }


type Model
    = Starting Samples
    | Live Workspace
    | Unavailable String


type Msg
    = EditorAction Editor.Action
    | CommandAction Console.Action
    | Response Decode.Value
    | Positioned


init : Decode.Value -> ( Model, Cmd Msg )
init flags =
    let
        samplesDecoder : Decode.Decoder Samples
        samplesDecoder =
            Decode.map5 Samples
                (Decode.field "plain" Decode.string)
                (Decode.field "wire" Decode.string)
                (Decode.field "sample" Decode.string)
                (Decode.field "pbSample" Decode.string)
                (Decode.field "fragment" Decode.string)
    in
    case Decode.decodeValue samplesDecoder flags of
        Err _ ->
            ( Unavailable "Invalid example data.", Cmd.none )

        Ok samples ->
            ( Starting samples, request (Editor.start 1 Document.Ordinary samples.plain) )


respond : Model -> Decode.Value -> Model
respond model payload =
    let
        jobs : List Int
        jobs =
            case model of
                Starting _ ->
                    [ 1 ]

                Live work ->
                    Editor.active work.editor ++ List.filterMap identity [ Console.active work.command ]

                Unavailable _ ->
                    []
    in
    case Protocol.route jobs payload of
        Err _ ->
            Unavailable "Malformed worker response."

        Ok Nothing ->
            model

        Ok (Just ( job, reply )) ->
            case model of
                Starting samples ->
                    case reply of
                        Converted result ->
                            if result.exact && result.value == samples.wire then
                                Live
                                    { samples = samples
                                    , serial = job
                                    , editor = Editor.init samples.plain samples.wire
                                    , command = Console.init samples.wire
                                    }

                            else
                                Unavailable "Example mismatch."

                        Failed message ->
                            Unavailable message

                        _ ->
                            Unavailable "Could not verify the opening example."

                Live work ->
                    if Console.active work.command == Just job then
                        Live { work | command = Console.accept reply work.command }

                    else
                        Live { work | editor = Editor.accept job reply work.editor }

                Unavailable _ ->
                    model


update : Msg -> Model -> ( Model, Cmd Msg )
update msg model =
    case ( msg, model ) of
        ( Response payload, Starting samples ) ->
            -- The browser resolves the initial hash before the asynchronous
            -- example check has finished and the command form exists.
            case respond model payload of
                Live work ->
                    if List.member samples.fragment [ "#command", "#guide", "#cli", "#demo" ] then
                        ( Live work
                        , Dom.getElement (String.dropLeft 1 samples.fragment)
                            |> Task.andThen (\element -> Dom.setViewport 0 (element.element.y - 16))
                            |> Task.attempt (always Positioned)
                        )

                    else
                        ( Live work, Cmd.none )

                other ->
                    ( other, Cmd.none )

        ( Response payload, _ ) ->
            ( respond model payload, Cmd.none )

        ( EditorAction action, Live work ) ->
            let
                next : Int
                next =
                    work.serial + 1

                ( editor, effect ) =
                    Editor.update next work.samples action work.editor
            in
            ( Live { work | editor = editor, serial = next }, Maybe.map request effect |> Maybe.withDefault Cmd.none )

        ( CommandAction action, Live work ) ->
            let
                next : Int
                next =
                    work.serial + 1

                ( console, effect ) =
                    Console.update next work.samples.wire action work.command
            in
            ( Live { work | command = console, serial = next }, request effect )

        ( Positioned, _ ) ->
            ( model, Cmd.none )

        _ ->
            ( model, Cmd.none )


view : Model -> Html Msg
view model =
    case model of
        Starting _ ->
            div [ attribute "role" "status" ] [ text "Checking the example in WebAssembly…" ]

        Unavailable reason ->
            Html.output [ id "status", attribute "data-state" "error", class "unavailable" ] [ text (reason ++ " Showing the static example.") ]

        Live work ->
            div [ class "workspace" ]
                [ Html.map EditorAction (Editor.view work.editor)
                , Html.map CommandAction (Console.view work.samples work.command)
                ]


main : Program Decode.Value Model Msg
main =
    Browser.element { init = init, view = view, update = update, subscriptions = always (receive Response) }
